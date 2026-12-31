//! A command-line front end to the reading list, for checking and moving
//! the data without the app.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Usage: works-read-cli [--data-dir <folder>] <command>

Commands:
  version   Print the version
  where     Print the data folder that would be used

The data folder is, in order: --data-dir, $WORKS_READ_DATA_DIR,
$XDG_DATA_HOME/works-read, ~/.local/share/works-read.";

/// What the owner asked for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Version,
    Where,
}

/// The command line, read.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    data_dir: Option<PathBuf>,
    command: Command,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut data_dir = None;
    let mut command = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data-dir") => {
                let folder = args.next().ok_or("--data-dir needs a folder after it")?;
                data_dir = Some(PathBuf::from(folder));
            }
            Some("version") if command.is_none() => command = Some(Command::Version),
            Some("where") if command.is_none() => command = Some(Command::Where),
            _ => return Err(format!("not understood: {}", arg.to_string_lossy())),
        }
    }
    Ok(Request {
        data_dir,
        command: command.ok_or("no command given")?,
    })
}

/// The data folder to use, from the choices in the order the usage text
/// gives. The environment is handed in so this can be tested.
fn data_dir(
    chosen: Option<PathBuf>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, String> {
    let set = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = chosen.or_else(|| set("WORKS_READ_DATA_DIR")) {
        return Ok(dir);
    }
    // The XDG rules say a relative XDG_DATA_HOME is to be ignored.
    if let Some(base) = set("XDG_DATA_HOME").filter(|p| p.is_absolute()) {
        return Ok(base.join("works-read"));
    }
    set("HOME")
        .map(|home| home.join(".local/share/works-read"))
        .ok_or_else(|| "no data folder: HOME is not set, so pass --data-dir".into())
}

fn run(request: Request) -> Result<String, String> {
    match request.command {
        Command::Version => Ok(format!("works-read {}", works_core::VERSION)),
        Command::Where => {
            let dir = data_dir(request.data_dir, |name| std::env::var_os(name))?;
            Ok(dir.display().to_string())
        }
    }
}

fn main() -> ExitCode {
    match parse(std::env::args_os().skip(1)).and_then(run) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("works-read-cli: {problem}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn reads_a_command_and_a_folder_in_either_order() {
        let expected = Request {
            data_dir: Some(PathBuf::from("/d")),
            command: Command::Where,
        };
        assert_eq!(parse(args(&["--data-dir", "/d", "where"])), Ok(expected));
        assert!(parse(args(&["where", "--data-dir", "/d"])).is_ok());
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        assert!(parse(args(&[])).is_err());
        assert!(parse(args(&["--data-dir"])).is_err());
        assert!(parse(args(&["delete-everything"])).is_err());
        assert!(parse(args(&["version", "where"])).is_err());
    }

    #[test]
    fn the_folder_comes_from_the_first_choice_that_is_set() {
        let all = [
            ("WORKS_READ_DATA_DIR", "/env"),
            ("XDG_DATA_HOME", "/xdg"),
            ("HOME", "/home/reader"),
        ];
        let dir = |chosen: Option<&str>, from: usize| {
            data_dir(chosen.map(PathBuf::from), env(&all[from..])).unwrap()
        };
        assert_eq!(dir(Some("/flag"), 0), PathBuf::from("/flag"));
        assert_eq!(dir(None, 0), PathBuf::from("/env"));
        assert_eq!(dir(None, 1), PathBuf::from("/xdg/works-read"));
        assert_eq!(
            dir(None, 2),
            PathBuf::from("/home/reader/.local/share/works-read")
        );
    }

    #[test]
    fn empty_and_relative_settings_are_passed_over() {
        let vars = [
            ("WORKS_READ_DATA_DIR", ""),
            ("XDG_DATA_HOME", "relative"),
            ("HOME", "/h"),
        ];
        assert_eq!(
            data_dir(None, env(&vars)).unwrap(),
            PathBuf::from("/h/.local/share/works-read")
        );
        assert!(data_dir(None, env(&[])).is_err());
    }
}
