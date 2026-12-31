use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{self, Path};
use std::process::Command;

use crate::heading;
use crate::scan::{Group, hash_file};

/// Hỏi từng nhóm xem giữ file nào, rồi chuyển các file còn lại vào Thùng rác.
/// Trả về `false` nếu có file không chuyển được.
pub fn ask_and_trash(
    groups: &[Group],
    mut input: impl BufRead,
    mut output: impl Write,
    move_to_trash: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<bool> {
    let mut all_moved = true;
    for group in groups {
        let count = group.paths.len();
        write!(output, "{}", heading(group))?;
        for (index, path) in group.paths.iter().enumerate() {
            writeln!(output, "  {}. {}", index + 1, path.display())?;
        }
        write!(output, "Giữ file số mấy? [1-{count}, Enter = bỏ qua] ")?;
        output.flush()?;

        let mut answer = String::new();
        if input.read_line(&mut answer)? == 0 {
            writeln!(output)?;
            break;
        }
        // Trả lời không hợp lệ thì không đụng vào file nào.
        let Some(keep) = answer
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|number| group.paths.get(number.checked_sub(1)?))
        else {
            writeln!(output, "Bỏ qua nhóm này.\n")?;
            continue;
        };
        for path in group.paths.iter().filter(|path| *path != keep) {
            match check_still_duplicate(keep, path).and_then(|()| move_to_trash(path)) {
                Ok(()) => writeln!(output, "Đã chuyển vào Thùng rác: {}", path.display())?,
                Err(error) => {
                    all_moved = false;
                    eprintln!("không chuyển {}: {error}", path.display());
                }
            }
        }
        writeln!(output)?;
    }
    Ok(all_moved)
}

/// File có thể đã đổi trong lúc chờ trả lời, nên kiểm tra lại ngay trước khi chuyển.
fn check_still_duplicate(keep: &Path, other: &Path) -> io::Result<()> {
    let (kept, removed) = (fs::symlink_metadata(keep)?, fs::symlink_metadata(other)?);
    // Nếu file giữ lại giờ chỉ là link tới file kia thì chuyển đi sẽ mất bản duy nhất.
    let separate_files = kept.is_file()
        && removed.is_file()
        && (kept.dev(), kept.ino()) != (removed.dev(), removed.ino());
    if separate_files && hash_file(keep, u64::MAX)? == hash_file(other, u64::MAX)? {
        Ok(())
    } else {
        Err(io::Error::other("file đã thay đổi sau khi quét"))
    }
}

/// Dùng lệnh `trash` có sẵn của macOS.
pub fn system_trash(path: &Path) -> io::Result<()> {
    // Đường dẫn tuyệt đối luôn bắt đầu bằng `/`, nên không bị hiểu nhầm là tùy chọn.
    let status = Command::new("/usr/bin/trash")
        .arg(path::absolute(path)?)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("lệnh trash báo lỗi ({status})")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::TempDir;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    /// Chạy với `answer`, xóa thẳng trong folder tạm thay vì dùng Thùng rác thật.
    fn run(paths: &[PathBuf], answer: &str) -> bool {
        let group = Group {
            size: 2,
            paths: paths.to_vec(),
        };
        ask_and_trash(&[group], answer.as_bytes(), io::sink(), |path| {
            fs::remove_file(path)
        })
        .unwrap()
    }

    #[test]
    fn keeps_only_the_chosen_file() {
        let dir = TempDir::new("trash-keep");
        let paths = ["a", "b", "c"].map(|name| dir.write(name, b"xx"));
        assert!(run(&paths, "2\n"));
        assert_eq!(paths.map(|path| path.exists()), [false, true, false]);
    }

    #[test]
    fn unclear_answers_move_nothing() {
        let dir = TempDir::new("trash-skip");
        let paths = ["a", "b"].map(|name| dir.write(name, b"xx"));
        for answer in ["", "\n", "0\n", "3\n", "-1\n", "y\n"] {
            assert!(run(&paths, answer));
            assert!(paths.iter().all(|path| path.exists()), "{answer:?}");
        }
    }

    #[test]
    fn files_changed_after_the_scan_are_not_moved() {
        let dir = TempDir::new("trash-changed");
        let paths = [dir.write("a", b"xx"), dir.write("b", b"yy")];
        assert!(!run(&paths, "1\n"));
        assert!(paths[1].exists());

        // File giữ lại bị thay bằng link tới file kia: symlink rồi hard link.
        fs::remove_file(&paths[0]).unwrap();
        symlink(&paths[1], &paths[0]).unwrap();
        assert!(!run(&paths, "1\n"));
        assert!(paths[1].exists());

        fs::remove_file(&paths[0]).unwrap();
        fs::hard_link(&paths[1], &paths[0]).unwrap();
        assert!(!run(&paths, "1\n"));
        assert!(paths[1].exists());
    }
}
