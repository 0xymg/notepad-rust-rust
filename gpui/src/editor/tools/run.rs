//! Parse literal arguments first. Never reparse document-derived values as command text.
use std::{
    path::Path,
    process::{Command, Stdio},
};

fn parse(text: &str) -> Result<Vec<String>, &'static str> {
    if text.len() > 4096 || text.chars().any(char::is_control) {
        return Err("Use a single command of at most 4,096 bytes.");
    }
    let argv = shlex::split(text).ok_or("Check the quotation marks.")?;
    if argv
        .first()
        .is_none_or(|s| !Path::new(s).is_absolute() || s.contains("$("))
    {
        return Err("Enter the full path of a program.");
    }
    Ok(argv)
}

pub(in crate::editor) fn validate(text: &str) -> Result<(), &'static str> {
    for arg in &parse(text)?[1..] {
        // Check the template before saving, even on a new, unsaved tab.
        expand(arg, Some(Path::new("/example/document.txt")), 1, 1)?;
    }
    Ok(())
}

fn expand(arg: &str, file: Option<&Path>, line: u32, column: u32) -> Result<String, &'static str> {
    let mut rest = arg;
    let mut out = String::new();
    while let Some((before, after)) = rest.split_once("$(") {
        out.push_str(before);
        let (key, tail) = after.split_once(')').ok_or("Unknown command variable.")?;
        rest = tail;
        match key {
            "CURRENT_LINE" => out.push_str(&line.to_string()),
            "CURRENT_COLUMN" => out.push_str(&column.to_string()),
            "FULL_CURRENT_PATH" | "CURRENT_DIRECTORY" | "FILE_NAME" | "NAME_PART" | "EXT_PART" => {
                let file = file.ok_or("Save the document first.")?;
                let value = match key {
                    "FULL_CURRENT_PATH" => Some(file.as_os_str()),
                    "CURRENT_DIRECTORY" => file.parent().map(Path::as_os_str),
                    "FILE_NAME" => file.file_name(),
                    "NAME_PART" => file.file_stem(),
                    _ => {
                        if file.extension().is_some() {
                            out.push('.');
                        }
                        Some(file.extension().unwrap_or_default())
                    }
                };
                out.push_str(value.and_then(|v| v.to_str()).ok_or("Invalid file path.")?);
            }
            _ => return Err("Unknown command variable."),
        }
    }
    out.push_str(rest);
    Ok(out)
}

pub(super) fn prepare(
    text: &str,
    file: Option<&Path>,
    line: u32,
    column: u32,
) -> Result<Command, &'static str> {
    let args = parse(text)?;
    let mut cmd = Command::new(&args[0]);
    for arg in &args[1..] {
        cmd.arg(expand(arg, file, line, column)?);
    }
    if let Some(dir) = file.and_then(Path::parent) {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn substitution_is_a_single_literal_argument() {
        let path = Path::new("/tmp/one two/ç $ (x) '$(CURRENT_LINE)'.txt");
        let cmd=prepare(r#""/Applications/My App" --file=$(FULL_CURRENT_PATH) "$(FILE_NAME)" "$(CURRENT_LINE):$(CURRENT_COLUMN)" """#,Some(path),13,4).unwrap();
        assert_eq!(cmd.get_program(), "/Applications/My App");
        assert_eq!(cmd.get_current_dir(), path.parent());
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "--file=/tmp/one two/ç $ (x) '$(CURRENT_LINE)'.txt",
                "ç $ (x) '$(CURRENT_LINE)'.txt",
                "13:4",
                ""
            ]
        );
    }

    #[test]
    fn names_extensions_and_unsaved_documents() {
        assert_eq!(
            expand(
                "$(CURRENT_DIRECTORY)/$(NAME_PART)$(EXT_PART)",
                Some(Path::new("/tmp/a.b.pdf")),
                1,
                1
            )
            .unwrap(),
            "/tmp/a.b.pdf"
        );
        assert_eq!(
            expand("$(EXT_PART)", Some(Path::new("/tmp/noext")), 1, 1).unwrap(),
            ""
        );
        assert!(prepare("/usr/bin/open $(FULL_CURRENT_PATH)", None, 1, 1).is_err());
        assert!(prepare("/usr/bin/open -a Calculator", None, 1, 1).is_ok());
    }

    #[test]
    fn flags_and_trailing_text_are_preserved() {
        let cmd = prepare(
            "/usr/bin/open -R $(FULL_CURRENT_PATH).bak",
            Some(Path::new("/tmp/a.txt")),
            1,
            1,
        )
        .unwrap();
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-R", "/tmp/a.txt.bak"]);
    }

    #[test]
    fn invalid_commands_are_rejected() {
        for value in [
            "",
            "relative",
            "/tmp/$(FILE_NAME)",
            "/a 'unfinished",
            "/a $(FOO)",
            "/a\n/b",
            "/a $(invalid",
        ] {
            assert!(validate(value).is_err(), "{value}");
            assert!(prepare(value, None, 1, 1).is_err(), "{value}");
        }
    }

    #[test]
    fn explicit_process_receives_expected_arguments() {
        let mut cmd = prepare(
            "/usr/bin/printf '%s' $(FILE_NAME)",
            Some(Path::new("/tmp/iki kelime.txt")),
            1,
            1,
        )
        .unwrap();
        let result = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert!(result.status.success(), "{cmd:?}: {result:?}");
        assert_eq!(result.stdout, "iki kelime.txt".as_bytes());
    }
}
