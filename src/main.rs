mod scan;

use std::path::Path;
use std::process::ExitCode;
use std::thread;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [root] = args.as_slice() else {
        eprintln!("cách dùng: tim-trung <folder>");
        return ExitCode::FAILURE;
    };
    let workers = thread::available_parallelism().map_or(1, |n| n.get());
    let (groups, errors) = scan::find_duplicates(Path::new(root), workers);

    for group in &groups {
        println!(
            "{} file giống nhau, mỗi file {}:",
            group.paths.len(),
            readable(group.size)
        );
        for path in &group.paths {
            println!("  {}", path.display());
        }
        println!();
    }
    let wasted = groups.iter().map(scan::Group::wasted).sum();
    println!(
        "{} nhóm trùng, có thể tiết kiệm {}",
        groups.len(),
        readable(wasted)
    );

    for (path, error) in &errors {
        eprintln!("không đọc được {}: {error}", path.display());
    }
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Đổi số byte sang đơn vị dễ đọc, tính theo 1000 giống Finder.
fn readable(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if value < 1000.0 {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{value:.1} {unit}")
            };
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
