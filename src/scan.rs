use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Các file có nội dung giống hệt nhau, mỗi file nặng `size` byte.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub size: u64,
    pub paths: Vec<PathBuf>,
}

impl Group {
    /// Dung lượng lấy lại được nếu chỉ giữ một file.
    pub fn wasted(&self) -> u64 {
        self.size * (self.paths.len() as u64 - 1)
    }
}

/// Những chỗ không đọc được, kèm lý do.
pub type Errors = Vec<(PathBuf, io::Error)>;

/// Số byte đầu file được hash trước để loại sớm các file khác nhau.
const PREFIX: u64 = 16 * 1024;

/// Bỏ qua file nhỏ hơn `min_size` byte. Số cuối cùng trong kết quả là số file bị bỏ qua
/// vì chỉ nằm trên iCloud.
pub fn find_duplicates(root: &Path, min_size: u64, workers: usize) -> (Vec<Group>, Errors, usize) {
    let (by_size, mut errors, cloud_only) = files_by_size(root, min_size);
    // Kích thước khác nhau thì nội dung chắc chắn khác, khỏi cần đọc file.
    let same_size = by_size.into_iter().filter(|(_, paths)| paths.len() > 1);
    let same_start = group_by_hash(same_size, PREFIX, workers, &mut errors);
    // File ngắn đã được đọc hết ở bước trên, chỉ file dài mới phải đọc cả nội dung.
    let (mut same_content, long): (Vec<_>, Vec<_>) = same_start
        .into_iter()
        .partition(|(size, _)| *size <= PREFIX);
    same_content.extend(group_by_hash(long, u64::MAX, workers, &mut errors));

    let mut groups: Vec<Group> = same_content
        .into_iter()
        .map(|(size, mut paths)| {
            paths.sort();
            Group { size, paths }
        })
        .collect();
    // Nhóm tốn chỗ nhất lên đầu.
    groups.sort_by(|a, b| {
        b.wasted()
            .cmp(&a.wasted())
            .then_with(|| a.paths.cmp(&b.paths))
    });
    (groups, errors, cloud_only)
}

/// Chia lại các nhóm theo hash của `limit` byte đầu, chỉ giữ nhóm còn từ hai file.
fn group_by_hash(
    groups: impl IntoIterator<Item = (u64, Vec<PathBuf>)>,
    limit: u64,
    workers: usize,
    errors: &mut Errors,
) -> Vec<(u64, Vec<PathBuf>)> {
    let files: Vec<(u64, PathBuf)> = groups
        .into_iter()
        .flat_map(|(size, paths)| paths.into_iter().map(move |path| (size, path)))
        .collect();
    let mut by_hash: HashMap<(u64, blake3::Hash), Vec<PathBuf>> = HashMap::new();
    for (index, hash) in hash_all(&files, limit, workers) {
        let (size, path) = files[index].clone();
        match hash {
            Ok(hash) => by_hash.entry((size, hash)).or_default().push(path),
            Err(error) => errors.push((path, error)),
        }
    }
    by_hash
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .map(|((size, _), paths)| (size, paths))
        .collect()
}

fn files_by_size(root: &Path, min_size: u64) -> (HashMap<u64, Vec<PathBuf>>, Errors, usize) {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut errors = Vec::new();
    let mut cloud_only = 0;
    let mut seen = HashSet::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) => {
                errors.push((folder, error));
                continue;
            }
        };
        for entry in entries {
            // `DirEntry::metadata` không đi theo symlink, nên không thể lặp vô hạn.
            let (path, metadata) = match entry {
                Ok(entry) => (entry.path(), entry.metadata()),
                Err(error) => (folder.clone(), Err(error)),
            };
            let metadata = match metadata {
                Ok(metadata) => metadata,
                Err(error) => {
                    errors.push((path, error));
                    continue;
                }
            };
            if metadata.is_dir() {
                folders.push(path);
            } else if metadata.is_file()
                // File rỗng luôn được bỏ qua.
                && metadata.len() >= min_size.max(1)
                // Hard link là cùng một file trên đĩa, xóa bớt không lấy lại được chỗ.
                && seen.insert((metadata.dev(), metadata.ino()))
            {
                if is_cloud_only(&metadata) {
                    cloud_only += 1;
                } else {
                    by_size.entry(metadata.len()).or_default().push(path);
                }
            }
        }
    }
    (by_size, errors, cloud_only)
}

/// File chỉ nằm trên iCloud, đọc nội dung sẽ khiến macOS tải nó về máy.
#[cfg(target_os = "macos")]
fn is_cloud_only(metadata: &fs::Metadata) -> bool {
    /// Lấy từ `sys/stat.h`.
    const SF_DATALESS: u32 = 0x4000_0000;
    std::os::macos::fs::MetadataExt::st_flags(metadata) & SF_DATALESS != 0
}

#[cfg(not(target_os = "macos"))]
fn is_cloud_only(_: &fs::Metadata) -> bool {
    false
}

/// Hash `limit` byte đầu của mọi file bằng `workers` luồng. Mỗi kết quả kèm vị trí của file trong `files`.
fn hash_all(
    files: &[(u64, PathBuf)],
    limit: u64,
    workers: usize,
) -> Vec<(usize, io::Result<blake3::Hash>)> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            // Mỗi luồng tự lấy file kế tiếp, nên file lớn không làm các luồng khác phải chờ.
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some((_, path)) = files.get(index) else {
                return done;
            };
            done.push((index, hash_file(path, limit)));
        }
    };
    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap())
            .collect()
    })
}

/// Hash tối đa `limit` byte đầu của file.
pub fn hash_file(path: &Path, limit: u64) -> io::Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    // Đọc từng khối nhỏ, không nạp cả file vào RAM.
    hasher.update_reader(File::open(path)?.take(limit))?;
    Ok(hasher.finalize())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// Folder tạm riêng cho mỗi test, tự xóa khi test kết thúc.
    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new(test: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("tim-trung-{test}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        pub fn write(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn groups_identical_files_with_the_most_wasteful_first() {
        let dir = TempDir::new("groups");
        let small = [dir.write("a", b"xx"), dir.write("sub/b", b"xx")];
        let big = [
            dir.write("c", b"yyyyy"),
            dir.write("sub/deep/d", b"yyyyy"),
            dir.write("sub/e", b"yyyyy"),
        ];
        dir.write("cung-kich-thuoc", b"zzzzz");
        dir.write("rieng", b"khong trung ai");

        let (groups, errors, _) = find_duplicates(&dir.0, 0, 4);
        assert!(errors.is_empty());
        assert_eq!(
            groups,
            [
                Group {
                    size: 5,
                    paths: big.to_vec()
                },
                Group {
                    size: 2,
                    paths: small.to_vec()
                },
            ]
        );
        assert_eq!(groups[0].wasted(), 10);
    }

    #[test]
    fn ignores_links_and_empty_files() {
        let dir = TempDir::new("links");
        let original = dir.write("goc", b"noi dung");
        fs::hard_link(&original, dir.0.join("hard")).unwrap();
        symlink(&original, dir.0.join("soft")).unwrap();
        symlink(&dir.0, dir.0.join("vong-lap")).unwrap();
        dir.write("rong-1", b"");
        dir.write("rong-2", b"");

        let (groups, errors, _) = find_duplicates(&dir.0, 0, 4);
        assert!(groups.is_empty(), "{groups:?}");
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn reports_unreadable_places_and_keeps_going() {
        let dir = TempDir::new("unreadable");
        let readable = vec![dir.write("a", b"xx"), dir.write("b", b"xx")];
        let locked_file = dir.write("c", b"xx");
        let locked_folder = dir.write("khoa/d", b"xx").parent().unwrap().to_path_buf();
        for path in [&locked_file, &locked_folder] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        }

        let (groups, errors, _) = find_duplicates(&dir.0, 0, 4);
        // Mở khóa trước khi kiểm tra, để folder tạm luôn xóa được.
        fs::set_permissions(&locked_folder, fs::Permissions::from_mode(0o700)).unwrap();

        assert_eq!(
            groups,
            [Group {
                size: 2,
                paths: readable
            }]
        );
        let mut failed: Vec<_> = errors.into_iter().map(|(path, _)| path).collect();
        failed.sort();
        assert_eq!(failed, [locked_file, locked_folder]);
    }

    #[test]
    fn one_worker_and_many_workers_agree() {
        let dir = TempDir::new("workers");
        for i in 0..200u32 {
            dir.write(&format!("{i}"), &(i % 60).to_le_bytes());
        }
        let (groups, ..) = find_duplicates(&dir.0, 0, 1);
        assert_eq!(groups.len(), 60);
        assert_eq!(groups, find_duplicates(&dir.0, 0, 8).0);
    }

    #[test]
    fn long_files_are_compared_past_the_prefix() {
        let dir = TempDir::new("prefix");
        let mut content = vec![7; PREFIX as usize + 1];
        let same = vec![dir.write("a", &content), dir.write("b", &content)];
        *content.last_mut().unwrap() = 8;
        dir.write("khac-byte-cuoi", &content);
        content[0] = 8;
        dir.write("khac-byte-dau", &content);

        let (groups, ..) = find_duplicates(&dir.0, 0, 4);
        assert_eq!(
            groups,
            [Group {
                size: PREFIX + 1,
                paths: same
            }]
        );
    }

    #[test]
    fn skips_files_below_the_minimum_size() {
        let dir = TempDir::new("min-size");
        for name in ["a", "b"] {
            dir.write(name, b"xx");
            dir.write(&format!("{name}-lon"), b"yyy");
        }
        let (groups, ..) = find_duplicates(&dir.0, 3, 4);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].size, 3);
    }
}
