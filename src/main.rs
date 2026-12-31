mod scan;
mod trash;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use scan::Group;

const USAGE: &str = "cách dùng: tim-trung [--min-size <kích thước>] [--trash] <folder>
  --min-size  bỏ qua file nhỏ hơn mức này, ví dụ 500, 10KB, 5MB, 1GB
  --trash     hỏi từng nhóm rồi chuyển các file trùng vào Thùng rác";

#[derive(Debug, PartialEq)]
struct Options {
    root: PathBuf,
    min_size: u64,
    trash: bool,
}

fn main() -> io::Result<ExitCode> {
    let Some(options) = parse_args(std::env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return Ok(ExitCode::FAILURE);
    };
    let workers = thread::available_parallelism().map_or(1, |n| n.get());
    let (groups, errors, cloud_only) =
        scan::find_duplicates(&options.root, options.min_size, workers);

    let mut all_moved = true;
    if options.trash {
        all_moved = trash::ask_and_trash(
            &groups,
            io::stdin().lock(),
            io::stdout(),
            trash::system_trash,
        )?;
    } else {
        match io::stdout().write_all(report(&groups).as_bytes()) {
            // `tim-trung ... | head` đóng ống sớm là chuyện bình thường.
            Err(error) if error.kind() != io::ErrorKind::BrokenPipe => return Err(error),
            _ => {}
        }
    }
    if cloud_only > 0 {
        eprintln!("bỏ qua {cloud_only} file chỉ nằm trên iCloud");
    }
    for (path, error) in &errors {
        eprintln!("không đọc được {}: {error}", path.display());
    }
    Ok(if errors.is_empty() && all_moved {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn parse_args(mut args: impl Iterator<Item = OsString>) -> Option<Options> {
    let (mut root, mut min_size, mut trash) = (None, 0, false);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--trash") => trash = true,
            Some("--min-size") => min_size = parse_size(args.next()?.to_str()?)?,
            Some(option) if option.starts_with('-') => return None,
            _ if root.is_some() => return None,
            _ => root = Some(arg.into()),
        }
    }
    Some(Options {
        root: root?,
        min_size,
        trash,
    })
}

/// Đọc kích thước như `500`, `10KB`, `5mb`, cùng đơn vị với `readable`.
fn parse_size(text: &str) -> Option<u64> {
    let unit_start = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(unit_start);
    let scale = match unit.to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "KB" => 1_000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(scale)
}

fn heading(group: &Group) -> String {
    let (count, size) = (group.paths.len(), readable(group.size));
    format!("{count} file giống nhau, mỗi file {size}:\n")
}

fn report(groups: &[Group]) -> String {
    let mut text = String::new();
    for group in groups {
        text += &heading(group);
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
    use super::*;

    #[test]
    fn sizes_are_readable() {
        assert_eq!(readable(0), "0 B");
        assert_eq!(readable(999), "999 B");
        assert_eq!(readable(1_500), "1.5 KB");
        assert_eq!(readable(2_000_000_000_000), "2.0 TB");
    }

    #[test]
    fn arguments_are_parsed() {
        let parse = |args: &[&str]| parse_args(args.iter().map(OsString::from));
        let options = |min_size, trash| {
            Some(Options {
                root: "x".into(),
                min_size,
                trash,
            })
        };
        assert_eq!(parse(&["x"]), options(0, false));
        assert_eq!(
            parse(&["--trash", "x", "--min-size", "5mb"]),
            options(5_000_000, true)
        );
        for wrong in [
            &[][..],
            &["x", "y"],
            &["--xoa", "x"],
            &["x", "--min-size"],
            &["x", "--min-size", "MB"],
            &["x", "--min-size", "5TB"],
            &["x", "--min-size", "99999999999GB"],
        ] {
            assert_eq!(parse(wrong), None, "{wrong:?}");
        }
    }
}
