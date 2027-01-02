//! Changes bash to a plan that we can run, or refuses it. A plan has only what `run.rs` does exactly as bash, so a thing that we do not
//! know cannot get past this file.

use brush_parser::ast::*;
use brush_parser::word::{
    self, BraceExpressionMember, BraceExpressionOrText, Parameter, ParameterExpr, SpecialParameter,
    TildeExpr, WordPiece, WordPieceWithSource,
};
use brush_parser::{Parser, ParserOptions};
use std::collections::BTreeSet;

use super::exec::{Programs, module_of};

#[derive(Debug, Clone)]
pub struct Refusal {
    pub what: String,
    pub instead: String,
}
pub type R<T> = Result<T, Refusal>;
pub fn refuse<T>(what: impl Into<String>, instead: impl Into<String>) -> R<T> {
    Err(Refusal { what: what.into(), instead: instead.into() })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    Always,
    IfOk,
    IfFailed,
}
pub type List = Vec<(When, Pipeline)>;
#[derive(Debug, Clone)]
pub struct Pipeline {
    pub not: bool,
    pub parts: Vec<Cmd>,
}
#[derive(Debug, Clone)]
pub struct Cmd {
    pub kind: Kind,
    pub redirects: Vec<Redirect>,
}
#[derive(Debug, Clone)]
pub enum Kind {
    Program(Vec<Word>),
    Assign(Vec<(String, Word)>),
    Group(List),
    Subshell(List),
    For(String, Vec<Word>, List),
    If(Vec<(List, List)>, Option<List>),
}
#[derive(Debug, Clone)]
pub enum Redirect {
    Null(u8),
    Dup(u8, u8),
    StdinNull,
    StdinFile(Word),
}
pub type Word = Vec<Piece>;
#[derive(Debug, Clone)]
pub enum Piece {
    /// Text, and if it was in quotes (then `*` is only a character).
    Text(String, bool),
    Var(String, bool),
    Status,
    Output(List, bool),
    Home,
}

const BUILTINS: &[&str] = &["cd", "echo", "true", "false", ":", "test", "[", "pwd", "rm"];
/// The commands of git that `run.rs` does itself: a worktree is in memory, and a fetch needs the network.
pub const OWN_GIT: [&str; 2] = ["worktree", "fetch"];
/// Variables that change how bash or a program works.
const SPECIAL: &[&str] = &[
    "IFS",
    "PATH",
    "HOME",
    "PWD",
    "OLDPWD",
    "LANG",
    "TZ",
    "TERM",
    "COLUMNS",
    "GLOBIGNORE",
    "POSIXLY_CORRECT",
    "BASH_ENV",
    "ENV",
];
/// Variables with a value that we do not give, which are not empty in bash.
const KNOWN: &[&str] = &["HOME", "PWD"];

struct Planner<'a> {
    programs: &'a Programs,
    opts: ParserOptions,
    set: BTreeSet<String>,
}

/// The plan of a script.
pub fn plan(script: &str, programs: &Programs) -> R<List> {
    let opts = ParserOptions { enable_extended_globbing: false, ..Default::default() };
    let mut p = Planner { programs, opts, set: BTreeSet::new() };
    p.script(script)
}

fn plain(w: &Word) -> Option<String> {
    w.iter().map(|p| if let Piece::Text(t, _) = p { Some(t.as_str()) } else { None }).collect()
}

impl Planner<'_> {
    fn script(&mut self, s: &str) -> R<List> {
        if s.contains('\0') {
            return refuse("a NUL character", "remove it");
        }
        let mut parser = Parser::new(std::io::Cursor::new(s), &self.opts);
        match parser.parse_program() {
            Ok(p) => {
                let mut l = vec![];
                for c in &p.complete_commands {
                    l.extend(self.list(c)?);
                }
                Ok(l)
            }
            Err(e) => refuse(
                format!("the script does not parse: {e}"),
                "correct the syntax, or use a simpler script",
            ),
        }
    }

    fn list(&mut self, l: &CompoundList) -> R<List> {
        let mut out = vec![];
        for CompoundListItem(a, sep) in &l.0 {
            if matches!(sep, SeparatorOperator::Async) {
                return refuse(
                    "a command in the background (`&`)",
                    "remove the `&`: each command runs to its end",
                );
            }
            out.push((When::Always, self.pipeline(&a.first)?));
            for x in &a.additional {
                out.push(match x {
                    AndOr::And(p) => (When::IfOk, self.pipeline(p)?),
                    AndOr::Or(p) => (When::IfFailed, self.pipeline(p)?),
                });
            }
        }
        Ok(out)
    }

    fn pipeline(&mut self, p: &brush_parser::ast::Pipeline) -> R<Pipeline> {
        if p.timed.is_some() {
            return refuse("`time`", "remove it");
        }
        Ok(Pipeline {
            not: p.bang,
            parts: p.seq.iter().map(|c| self.command(c)).collect::<R<_>>()?,
        })
    }

    fn command(&mut self, c: &Command) -> R<Cmd> {
        match c {
            Command::Simple(s) => self.simple(s),
            Command::Function(_) => refuse("a function", "write the commands where you need them"),
            Command::Compound(c, r) => {
                let redirects = match r {
                    Some(r) => {
                        r.0.iter().map(|r| self.redirect(r)).collect::<R<Vec<_>>>()?.concat()
                    }
                    None => vec![],
                };
                let kind = match c {
                    CompoundCommand::BraceGroup(b) => Kind::Group(self.list(&b.list)?),
                    CompoundCommand::Subshell(b) => Kind::Subshell(self.list(&b.list)?),
                    CompoundCommand::ForClause(f) => {
                        let Some(v) = &f.values else {
                            return refuse(
                                "`for` with no `in`",
                                "write `for x in a b c; do ...; done`",
                            );
                        };
                        let v = self.words(v.iter())?;
                        self.name(&f.variable_name)?;
                        Kind::For(f.variable_name.clone(), v, self.list(&f.body.list)?)
                    }
                    CompoundCommand::IfClause(i) => {
                        let mut arms = vec![(self.list(&i.condition)?, self.list(&i.then)?)];
                        let mut last = None;
                        for e in i.elses.iter().flatten() {
                            match &e.condition {
                                Some(c) => arms.push((self.list(c)?, self.list(&e.body)?)),
                                None => last = Some(self.list(&e.body)?),
                            }
                        }
                        Kind::If(arms, last)
                    }
                    CompoundCommand::WhileClause(_) | CompoundCommand::UntilClause(_) => {
                        return refuse(
                            "`while` and `until`",
                            "use `for x in $(...); do ...; done`",
                        );
                    }
                    CompoundCommand::CaseClause(_) => {
                        return refuse("`case`", "use `if [ \"$x\" = a ]; then ...; fi`");
                    }
                    CompoundCommand::ExtendedTest(_) => {
                        return refuse("`[[ ... ]]`", "use `[ ... ]`");
                    }
                    CompoundCommand::Arithmetic(_) | CompoundCommand::ArithmeticForClause(_) => {
                        return refuse("arithmetic `((...))`", "calculate the number yourself");
                    }
                    CompoundCommand::Coprocess(_) => return refuse("`coproc`", "use a pipe"),
                };
                Ok(Cmd { kind, redirects })
            }
        }
    }

    fn name(&mut self, n: &str) -> R<()> {
        if SPECIAL.contains(&n) || n.starts_with("LC_") || n.starts_with("BASH") {
            return refuse(format!("a new value for ${n}"), "use a different name");
        }
        self.set.insert(n.into());
        Ok(())
    }

    fn simple(&mut self, s: &SimpleCommand) -> R<Cmd> {
        let (mut words, mut assigns, mut redirects) = (vec![], vec![], vec![]);
        for p in s.prefix.iter().flat_map(|p| &p.0) {
            match p {
                CommandPrefixOrSuffixItem::IoRedirect(r) => redirects.extend(self.redirect(r)?),
                CommandPrefixOrSuffixItem::AssignmentWord(a, _) => assigns.push(a),
                _ => return refuse("`<(...)`", "use a pipe"),
            }
        }
        if let Some(w) = &s.word_or_name {
            words.push(w);
        }
        for p in s.suffix.iter().flat_map(|p| &p.0) {
            match p {
                CommandPrefixOrSuffixItem::IoRedirect(r) => redirects.extend(self.redirect(r)?),
                CommandPrefixOrSuffixItem::Word(w)
                | CommandPrefixOrSuffixItem::AssignmentWord(_, w) => words.push(w),
                CommandPrefixOrSuffixItem::ProcessSubstitution(..) => {
                    return refuse("`<(...)`", "use a pipe");
                }
            }
        }
        if words.is_empty() {
            let mut v = vec![];
            for a in assigns {
                let (AssignmentName::VariableName(n), AssignmentValue::Scalar(w), false) =
                    (&a.name, &a.value, a.append)
                else {
                    return refuse(
                        "an array or `+=`",
                        "use words: `for x in a b c`, or `x=\"$x more\"`",
                    );
                };
                let w = self.word(&w.value)?;
                self.name(n)?;
                v.push((n.clone(), w));
            }
            return Ok(Cmd { kind: Kind::Assign(v), redirects });
        }
        if !assigns.is_empty() {
            return refuse(
                "`NAME=value command`",
                "remove the variable: the programs here need none",
            );
        }
        let words = self.words(words.into_iter())?;
        let Some(name) = plain(&words[0]) else {
            return refuse(
                "a command name that comes from a variable",
                "write the name of the program",
            );
        };
        if name != "["
            && matches!(&words[0][..], [Piece::Text(t, false)] if t.contains(['*', '?', '[']))
        {
            return refuse("a command name with `*`", "write the name of the program");
        }
        self.program(&name)?;
        check_args(&name, &words.iter().map(plain).collect::<Vec<_>>())?;
        Ok(Cmd { kind: Kind::Program(words), redirects })
    }

    fn program(&self, name: &str) -> R<()> {
        if BUILTINS.contains(&name) {
            return Ok(());
        }
        if name.contains('/') {
            return refuse(format!("the program {name}"), "use the name only, for example `rg`");
        }
        if matches!(
            name,
            "mkdir" | "cp" | "mv" | "touch" | "tee" | "rmdir" | "ln" | "chmod" | "dd" | "truncate"
        ) {
            return refuse(format!("`{name}`: nothing can be written"), "only read");
        }
        let instead = match name {
            "xargs" => "use `for x in $(...); do ...; done`, or give the files to the program",
            "while" | "read" => "use `for x in $(...)`",
            "env" | "export" | "set" | "shopt" | "unset" | "source" | "." | "eval" | "exec"
            | "alias" | "declare" | "local" | "command" | "type" | "which" => {
                "remove it: the programs that you have are fixed"
            }
            _ => {
                "use rg, grep, sed, find, awk, cat, head, tail, nl, ls, sort, uniq, wc, cut, tr, diff, comm, paste, jq"
            }
        };
        match module_of(name) {
            Some(m) if self.programs.has(m) => Ok(()),
            Some(_) if name == "git" => refuse("`git`", "read the files in the folder"),
            _ if name.starts_with("python") => {
                refuse("`python3`", "use rg, sed and awk, or read the files")
            }
            _ => refuse(format!("`{name}`: there is no such program here"), instead),
        }
    }

    fn redirect(&mut self, r: &IoRedirect) -> R<Vec<Redirect>> {
        let write = || {
            refuse("a redirect that writes a file", "send the text to the output, or use a pipe")
        };
        Ok(match r {
            IoRedirect::File(fd, kind, target) => {
                let out = fd.unwrap_or(1);
                match (kind, target) {
                    (
                        IoFileRedirectKind::Write
                        | IoFileRedirectKind::Append
                        | IoFileRedirectKind::Clobber,
                        IoFileRedirectTarget::Filename(w),
                    ) => {
                        if w.value != "/dev/null" {
                            return write();
                        }
                        if out != 1 && out != 2 {
                            return refuse(format!("a redirect of {out}"), "use 1 or 2");
                        }
                        vec![Redirect::Null(out as u8)]
                    }
                    (IoFileRedirectKind::DuplicateOutput, t) => {
                        let to = match t {
                            IoFileRedirectTarget::Fd(n) => n.to_string(),
                            IoFileRedirectTarget::Duplicate(w) => w.value.clone(),
                            _ => String::new(),
                        };
                        match (out, &*to) {
                            (1 | 2, "1") => vec![Redirect::Dup(out as u8, 1)],
                            (1 | 2, "2") => vec![Redirect::Dup(out as u8, 2)],
                            _ => {
                                return refuse(
                                    "this redirect",
                                    "use `2>&1`, `2>/dev/null` or `>/dev/null`",
                                );
                            }
                        }
                    }
                    (IoFileRedirectKind::Read, IoFileRedirectTarget::Filename(w))
                        if fd.unwrap_or(0) == 0 =>
                    {
                        if w.value == "/dev/null" {
                            vec![Redirect::StdinNull]
                        } else {
                            vec![Redirect::StdinFile(self.word(&w.value)?)]
                        }
                    }
                    _ => {
                        return refuse(
                            "this redirect",
                            "use `2>&1`, `2>/dev/null` or `>/dev/null`",
                        );
                    }
                }
            }
            IoRedirect::OutputAndError(w, _) if w.value == "/dev/null" => {
                vec![Redirect::Null(1), Redirect::Null(2)]
            }
            IoRedirect::OutputAndError(..) => return write(),
            IoRedirect::HereDocument(..) => {
                return refuse("a here-document (`<<`)", "give the text as an argument in quotes");
            }
            IoRedirect::HereString(..) => {
                return refuse("a here-string (`<<<`)", "use `echo ... |`");
            }
        })
    }

    /// The words of a command: `{a,b}` makes more than one word.
    fn words<'w>(&mut self, ws: impl Iterator<Item = &'w brush_parser::ast::Word>) -> R<Vec<Word>> {
        let mut out = vec![];
        for w in ws {
            for text in self.braces(&w.value)? {
                out.push(self.word(&text)?);
            }
        }
        Ok(out)
    }

    fn braces(&self, w: &str) -> R<Vec<String>> {
        if !w.contains('{') {
            return Ok(vec![w.into()]);
        }
        match word::parse_brace_expansions(w, &self.opts) {
            Ok(None) => Ok(vec![w.into()]),
            Ok(Some(p)) => expand_braces(&p),
            Err(e) => refuse(format!("`{w}`: {e}"), "write each word"),
        }
    }

    fn word(&mut self, text: &str) -> R<Word> {
        match word::parse(text, &self.opts) {
            Ok(p) => {
                let mut w = vec![];
                self.pieces(&p, false, &mut w)?;
                Ok(w)
            }
            Err(e) => refuse(format!("`{text}`: {e}"), "use simpler quotes"),
        }
    }

    fn pieces(&mut self, ps: &[WordPieceWithSource], quoted: bool, out: &mut Word) -> R<()> {
        for p in ps {
            match &p.piece {
                WordPiece::Text(t) => out.push(Piece::Text(t.clone(), quoted)),
                WordPiece::SingleQuotedText(t) => out.push(Piece::Text(t.clone(), true)),
                WordPiece::DoubleQuotedSequence(v) => {
                    // "" is an argument with no characters.
                    out.push(Piece::Text(String::new(), true));
                    self.pieces(v, true, out)?
                }
                WordPiece::EscapeSequence(e) => {
                    let c = e.strip_prefix('\\').unwrap_or(e);
                    if c == "\n" {
                        continue;
                    }
                    out.push(Piece::Text(c.into(), true));
                }
                WordPiece::AnsiCQuotedText(t) => match ansi(t) {
                    Some(t) => out.push(Piece::Text(t, true)),
                    None => {
                        return refuse(
                            "this escape in `$'...'`",
                            "use '...' or \\n, \\t, \\\\ and \\'",
                        );
                    }
                },
                WordPiece::GettextDoubleQuotedSequence(_) => {
                    return refuse("`$\"...\"`", "use \"...\"");
                }
                WordPiece::TildeExpansion(TildeExpr::Home) => out.push(Piece::Home),
                WordPiece::TildeExpansion(_) => return refuse("`~user`", "write the path"),
                WordPiece::ParameterExpansion(ParameterExpr::Parameter {
                    parameter,
                    indirect: false,
                }) => match parameter {
                    Parameter::Named(n) => {
                        if !self.set.contains(n) && !KNOWN.contains(&&**n) {
                            return refuse(
                                format!("${n}: the script gives it no value"),
                                format!(
                                    "write {n}=... first, or use '...' when you mean the character $"
                                ),
                            );
                        }
                        out.push(Piece::Var(n.clone(), quoted));
                    }
                    Parameter::Special(SpecialParameter::LastExitStatus) => out.push(Piece::Status),
                    o => return refuse(format!("`{o}`"), "use a variable with a name"),
                },
                WordPiece::ParameterExpansion(_) => {
                    return refuse(
                        "`${name...}` with an operator",
                        "use `$name`, and sed, basename or dirname to change it",
                    );
                }
                WordPiece::CommandSubstitution(s) => {
                    if s.trim_start().starts_with('<') {
                        return refuse("`$(<file)`", "use `$(cat file)`");
                    }
                    // It runs in a shell of its own: a variable that it sets does not come out.
                    let before = self.set.clone();
                    let l = self.script(s)?;
                    self.set = before;
                    out.push(Piece::Output(l, quoted));
                }
                WordPiece::BackquotedCommandSubstitution(_) => {
                    return refuse(
                        "a command in backquotes",
                        "use `$(...)`, or '...' when you mean the character `",
                    );
                }
                WordPiece::ArithmeticExpression(_) => {
                    return refuse("`$((...))`", "calculate the number yourself");
                }
            }
        }
        Ok(())
    }
}

fn expand_braces(ps: &[BraceExpressionOrText]) -> R<Vec<String>> {
    let mut out = vec![String::new()];
    for p in ps {
        let alts = match p {
            BraceExpressionOrText::Text(t) => vec![t.clone()],
            BraceExpressionOrText::Expr(ms) => {
                let mut v = vec![];
                for m in ms {
                    match m {
                        BraceExpressionMember::Child(c) => v.extend(expand_braces(c)?),
                        BraceExpressionMember::NumberSequence {
                            start,
                            end,
                            increment: 1 | -1,
                            zero_padded_width: None,
                        } if (start - end).abs() < 10_000 => {
                            if start <= end {
                                v.extend((*start..=*end).map(|n| n.to_string()))
                            } else {
                                v.extend((*end..=*start).rev().map(|n| n.to_string()))
                            }
                        }
                        _ => return refuse("this `{a..b}`", "write each word"),
                    }
                }
                v
            }
        };
        out = out.iter().flat_map(|a| alts.iter().map(move |b| format!("{a}{b}"))).collect();
    }
    Ok(out)
}

fn ansi(t: &str) -> Option<String> {
    let (mut out, mut it) = (String::new(), t.chars());
    while let Some(c) = it.next() {
        out.push(if c != '\\' {
            c
        } else {
            match it.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '\\' => '\\',
                '\'' => '\'',
                '"' => '"',
                _ => return None,
            }
        });
    }
    Some(out)
}

/// If a `find` ends with `-exec rm -rf {} +`. It removes only worktrees.
pub fn ends_with_rm(args: &[Option<String>]) -> bool {
    let end: Vec<_> = args.iter().rev().take(5).rev().flatten().map(|arg| &**arg).collect();
    matches!(end[..], ["-exec", "rm", "-rf", "{}", "+" | ";"])
}

/// Options of a real program that write, or start a second program. `None` is an argument that
/// only a run knows: `run.rs` calls this again with the final arguments.
pub fn check_args(name: &str, args: &[Option<String>]) -> R<()> {
    if name == "git" {
        return check_git(args);
    }
    let no = |a: &str, instead: &str| refuse(format!("`{name} {a}`"), instead);
    for a in args.iter().skip(1).flatten() {
        let a = &**a;
        match name {
            // `run.rs` does this one itself.
            "find" if a == "-exec" && ends_with_rm(args) => {}
            "find" if matches!(a, "-exec" | "-execdir" | "-ok" | "-okdir") => {
                return no(a, "use `for f in $(find ...); do ...; done`");
            }
            "find" if matches!(a, "-delete" | "-fprint" | "-fprintf" | "-fls" | "-fprint0") => {
                return no(a, "only read");
            }
            "sed"
                if a == "--in-place"
                    || a.starts_with("--in-place=")
                    || (a.starts_with("-i") || a.starts_with("-ni") || a.starts_with("-Ei")) =>
            {
                return no(a, "print the text: nothing can be written");
            }
            "rg" if a == "--pre"
                || a.starts_with("--pre=")
                || a == "-z"
                || a == "--search-zip"
                || a == "--hostname-bin" =>
            {
                return no(a, "search the files as they are");
            }
            "sort"
                if a.starts_with("-o")
                    || a.starts_with("--output")
                    || a.starts_with("--compress") =>
            {
                return no(a, "send the text to the output");
            }
            "tail" if matches!(a, "-f" | "-F" | "--retry") || a.starts_with("--follow") => {
                return no(a, "read the end of the file one time");
            }
            "printf" if a == "-v" => return no(a, "use `x=$(printf ...)`"),
            "awk"
                if a.contains("system(")
                    || a.contains("getline") && a.contains('|')
                    || a.replace(' ', "").contains("|\"") =>
            {
                return refuse(
                    "a second program in `awk` (`system`, or `|` and a command)",
                    "use a pipe of the shell",
                );
            }
            _ => {}
        }
    }
    if name == "printf"
        && args.get(1).is_some_and(|f| {
            f.as_ref().is_some_and(|f| f.contains("%(") || f.contains("%q") || f.contains("%b"))
        })
    {
        return no("%q, %b and %(", "use %s and %d");
    }
    Ok(())
}

/// The commands of git that only read, and need no second process.
const GIT: &[&str] = &[
    "show",
    "grep",
    "log",
    "ls-tree",
    "rev-parse",
    "status",
    "diff",
    "cat-file",
    "merge-base",
    "rev-list",
    "branch",
    "blame",
    "ls-files",
    "shortlog",
    "describe",
    "name-rev",
    "for-each-ref",
    "show-ref",
    "diff-tree",
    "tag",
    "remote",
];

fn check_git(args: &[Option<String>]) -> R<()> {
    let mut it = args.iter().skip(1);
    let no = |what: String, instead: &str| refuse(what, instead);
    let command = loop {
        match it.next() {
            Some(Some(a)) if a == "-C" => {
                it.next();
            }
            Some(Some(a)) if a == "--no-pager" => {}
            Some(Some(a)) if a.starts_with('-') => {
                return no(
                    format!("`git {a}`"),
                    "only `-C <folder>` and `--no-pager` can be before the command",
                );
            }
            Some(Some(a)) => break &**a,
            Some(None) => {
                return no(
                    "a git command that comes from a variable".into(),
                    "write the name of the command",
                );
            }
            None => {
                return no(
                    "`git` with no command".into(),
                    "write a command, for example `git log`",
                );
            }
        }
    };
    if OWN_GIT.contains(&command) {
        return Ok(());
    }
    if !GIT.contains(&command) {
        return no(
            format!("`git {command}`"),
            "git only reads here: use show, grep, log, diff, blame, ls-tree, ls-files, rev-parse, status",
        );
    }
    let rest: Vec<&str> = it.flatten().map(|a| &**a).collect();
    for a in &rest {
        if *a == "--" {
            break;
        }
        if a.starts_with("--output")
            || a.starts_with("--open-files-in-pager")
            || a.starts_with("--ext-diff")
            || a.starts_with("--textconv")
            || command == "grep" && a.starts_with("-O")
        {
            return no(format!("`git {command} {a}`"), "remove the option");
        }
    }
    // These make or delete something when they have a name.
    let lists = match command {
        "branch" => {
            rest.iter().all(|a| {
                a.starts_with('-')
                    && !matches!(*a, "-d" | "-D" | "-m" | "-M" | "-c" | "-C" | "-f" | "-u")
                    && !a.starts_with("--set")
                    && !a.starts_with("--unset")
                    && !a.starts_with("--edit")
            }) || rest.iter().any(|a| {
                matches!(
                    *a,
                    "--contains" | "--list" | "-l" | "--merged" | "--no-merged" | "--points-at"
                )
            })
        }
        "tag" => {
            rest.is_empty()
                || rest.iter().any(|a| matches!(*a, "-l" | "--list" | "--contains" | "--points-at"))
        }
        "remote" => rest.is_empty() || rest == ["-v"],
        _ => true,
    };
    if lists { Ok(()) } else { no(format!("`git {command}` that changes something"), "only read") }
}
