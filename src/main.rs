mod scan;

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::thread;

use scan::Group;

fn main() -> io::Result<ExitCode> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [root] = args.as_slice() else {
        eprintln!("cách dùng: tim-trung <folder>");
        return Ok(ExitCode::FAILURE);
    };
    let workers = thread::available_parallelism().map_or(1, |n| n.get());
    let (groups, errors) = scan::find_duplicates(Path::new(root), workers);

    match io::stdout().write_all(report(&groups).as_bytes()) {
        // `tim-trung ... | head` đóng ống sớm là chuyện bình thường.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => return Err(error),
        _ => {}
    }
    for (path, error) in &errors {
        eprintln!("không đọc được {}: {error}", path.display());
    }
    Ok(if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn report(groups: &[Group]) -> String {
    let mut text = String::new();
    for group in groups {
        let (count, size) = (group.paths.len(), readable(group.size));
        text += &format!("{count} file giống nhau, mỗi file {size}:\n");
        for path in &group.paths {
            text += &format!("  {}\n", path.display());
        }
        text += "\n";
    }
    let wasted = readable(groups.iter().map(Group::wasted).sum());
    text += &format!("{} nhóm trùng, có thể tiết kiệm {wasted}\n", groups.len());
    text
}

/// Đổi số byte sang đơn vị dễ đọc, tính theo 1000 giống Finder.
fn readable(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    for unit in ["KB", "MB", "GB"] {
        if value < 1000.0 {
            return format!("{value:.1} {unit}");
        }
        value /= 1000.0;
    }
    format!("{value:.1} TB")
}

#[cfg(test)]
mod tests {
    use super::readable;

    #[test]
    fn sizes_are_readable() {
        assert_eq!(readable(0), "0 B");
        assert_eq!(readable(999), "999 B");
        assert_eq!(readable(1_500), "1.5 KB");
        assert_eq!(readable(2_000_000_000_000), "2.0 TB");
    }
}
