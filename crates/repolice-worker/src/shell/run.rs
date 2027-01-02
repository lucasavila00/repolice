//! Runs a plan. A refusal that only a run can find (for example a `\*` in a variable) throws the output away: no program can change
//! anything, so it is the same as a refusal before.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use super::exec::{Programs, module_of};
use super::io::{Input, Io, Sink};
use super::plan::{
    Cmd, Kind, List, OWN_GIT, Piece, Pipeline, Redirect, Refusal, When, Word, check_args,
    ends_with_rm, refuse,
};
use super::vfs::{Is, Vfs};

#[derive(Debug)]
pub enum Stop {
    Refused(Refusal),
    Broken(String),
}
impl From<Refusal> for Stop {
    fn from(r: Refusal) -> Stop {
        Stop::Refused(r)
    }
}
type R<T> = Result<T, Stop>;

#[derive(Clone)]
pub struct Shell<'a> {
    pub programs: &'a Programs,
    pub files: Arc<Vfs>,
    pub home: String,
    pub cwd: String,
    pub vars: BTreeMap<String, String>,
    pub status: i32,
    /// It gets a commit from the origin of the repository.
    pub fetch: &'a (dyn Fn(&str) -> Result<(), String> + Sync),
    /// Each program stops at this time.
    pub until: Instant,
}

/// The characters of one argument, and if each was in quotes.
type Field = Vec<(char, bool)>;

/// `/a/./b/../c` is `/a/c`, as `cd` of bash does it.
pub fn normal(p: &str) -> String {
    let mut v: Vec<&str> = vec![];
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            c => v.push(c),
        }
    }
    format!("/{}", v.join("/"))
}

impl Shell<'_> {
    fn path(&self, p: &str) -> String {
        if p.starts_with('/') { p.into() } else { format!("{}/{p}", self.cwd) }
    }

    pub fn list(&mut self, l: &List, io: &Io) -> R<()> {
        for (when, p) in l {
            if *when == When::Always || (*when == When::IfOk) == (self.status == 0) {
                self.pipeline(p, io)?;
            }
        }
        Ok(())
    }

    fn pipeline(&mut self, p: &Pipeline, io: &Io) -> R<()> {
        if Instant::now() >= self.until {
            return Err(Stop::Broken(super::TOO_LONG.to_owned()));
        }
        if let [one] = &p.parts[..] {
            self.command(one, io)?;
        } else {
            // Each part is a shell of its own. It runs to its end, and then the next part reads.
            let (mut stdin, n) = (io.stdin.clone(), p.parts.len());
            for (i, c) in p.parts.iter().enumerate() {
                let out = if i + 1 == n { io.out.clone() } else { Sink::buf() };
                let mut sub = self.clone();
                sub.command(c, &Io { stdin, out: out.clone(), err: io.err.clone() })?;
                if i + 1 == n {
                    self.status = sub.status;
                    break;
                }
                stdin = Input::new(out.take());
            }
        }
        if p.not {
            self.status = (self.status == 0) as i32;
        }
        Ok(())
    }

    fn command(&mut self, c: &Cmd, io: &Io) -> R<()> {
        // bash expands the words before the redirects.
        let args = if let Kind::Program(w) = &c.kind { self.fields(w, io)? } else { vec![] };
        let mut io = io.clone();
        for r in &c.redirects {
            let get = |io: &Io, n| if n == 1 { io.out.clone() } else { io.err.clone() };
            let (fd, to) = match r {
                Redirect::Null(fd) => (*fd, Sink::Null),
                Redirect::Dup(fd, to) => (*fd, get(&io, *to)),
                Redirect::StdinNull => {
                    io.stdin = Input::Null;
                    continue;
                }
                Redirect::StdinFile(w) => {
                    let f = self.fields(std::slice::from_ref(w), &io)?;
                    let [f] = &f[..] else {
                        self.fail(&io, 1, "bash: line 1: ambiguous redirect".into());
                        return Ok(());
                    };
                    match self.files.read_file(&self.path(f)) {
                        Some(b) => io.stdin = Input::new(b),
                        None => {
                            self.fail(
                                &io,
                                1,
                                format!("bash: line 1: {f}: No such file or directory"),
                            );
                            return Ok(());
                        }
                    }
                    continue;
                }
            };
            if fd == 1 { io.out = to } else { io.err = to }
        }
        match &c.kind {
            Kind::Program(_) => self.program(args, &io),
            Kind::Assign(v) => {
                self.status = 0;
                for (n, w) in v {
                    let t = self.text(w, &io)?;
                    self.vars.insert(n.clone(), t);
                }
                Ok(())
            }
            Kind::Group(l) => self.list(l, &io),
            Kind::Subshell(l) => {
                let mut sub = self.clone();
                sub.list(l, &io)?;
                self.status = sub.status;
                Ok(())
            }
            Kind::For(n, w, body) => {
                let values = self.fields(w, &io)?;
                self.status = 0;
                for v in values {
                    self.vars.insert(n.clone(), v);
                    self.list(body, &io)?;
                }
                Ok(())
            }
            Kind::If(arms, last) => {
                for (cond, then) in arms {
                    self.list(cond, &io)?;
                    if self.status == 0 {
                        return self.list(then, &io);
                    }
                }
                self.status = 0;
                match last {
                    Some(l) => self.list(l, &io),
                    None => Ok(()),
                }
            }
        }
    }

    fn fail(&mut self, io: &Io, code: i32, text: String) {
        self.status = code;
        io.err.write(format!("{text}\n").as_bytes());
    }

    fn program(&mut self, args: Vec<String>, io: &Io) -> R<()> {
        let name = args[0].clone();
        let rest: Vec<&str> = args[1..].iter().map(|s| &**s).collect();
        match &*name {
            "true" | ":" => self.status = 0,
            "false" => self.status = 1,
            "pwd" if rest.is_empty() => {
                io.out.write(format!("{}\n", self.cwd).as_bytes());
                self.status = 0
            }
            "pwd" => return Ok(refuse("`pwd` with an option", "use `pwd`")?),
            "echo" => {
                io.out.write(echo(&rest)?.as_bytes());
                self.status = 0
            }
            "test" | "[" => {
                let a = if name == "[" {
                    match rest.split_last() {
                        Some((&"]", a)) => a,
                        _ => {
                            self.fail(io, 2, "bash: line 1: [: missing `]'".into());
                            return Ok(());
                        }
                    }
                } else {
                    &rest[..]
                };
                self.status = !self.test(a)? as i32;
            }
            "cd" => {
                let to = match rest[..] {
                    [] => self.home.clone(),
                    [p] if !p.starts_with('-') && !p.is_empty() => p.into(),
                    _ => {
                        return Ok(refuse(
                            "`cd` with an option, `-` or more than one folder",
                            "write `cd <folder>`",
                        )?);
                    }
                };
                let p = normal(&self.path(&to));
                match self.files.stat(&self.path(&to), true) {
                    Some(Is::Dir) => {
                        self.cwd = p;
                        self.status = 0
                    }
                    Some(_) => self.fail(io, 1, format!("bash: line 1: cd: {to}: Not a directory")),
                    None => self.fail(
                        io,
                        1,
                        format!("bash: line 1: cd: {to}: No such file or directory"),
                    ),
                }
            }
            "rm" => match rest[..] {
                ["-rf" | "-fr", ref paths @ ..] | ["-r", "-f", ref paths @ ..] => {
                    self.status = 0;
                    for path in paths {
                        self.remove(path, io);
                    }
                }
                _ => refuse(
                    "`rm` without `-rf`",
                    "only `rm -rf` of a worktree of yours works: nothing else can change",
                )?,
            },
            "find" if ends_with_rm(&args.iter().cloned().map(Some).collect::<Vec<_>>()) => {
                let (out, mut args) = (Sink::buf(), args);
                args.truncate(args.len() - 5);
                args.push("-print".to_owned());
                self.program(args, &Io { out: out.clone(), ..io.clone() })?;
                let status = self.status;
                for path in String::from_utf8_lossy(&out.take()).lines() {
                    self.remove(path, io);
                }
                self.status = self.status.max(status);
            }
            "git" if rest.first().is_some_and(|name| OWN_GIT.contains(name)) => {
                self.git(&rest, io)?
            }
            _ => {
                check_args(&name, &args.iter().cloned().map(Some).collect::<Vec<_>>())?;
                let module =
                    module_of(&name).ok_or_else(|| Stop::Broken(format!("no program {name}")))?;
                let env = [
                    ("PWD", &*self.cwd),
                    ("HOME", &*self.home),
                    ("PATH", "/bin"),
                    ("LC_ALL", "C.UTF-8"),
                    ("GIT_CONFIG_NOSYSTEM", "1"),
                    ("GIT_OPTIONAL_LOCKS", "0"),
                    // WASI has no mode of a file, so git must not compare it.
                    ("GIT_CONFIG_COUNT", "1"),
                    ("GIT_CONFIG_KEY_0", "core.fileMode"),
                    ("GIT_CONFIG_VALUE_0", "false"),
                ];
                self.status = self
                    .programs
                    .run(module, &args, &env, &self.files, io, self.until)
                    .map_err(|error| Stop::Broken(format!("{name}: {error}")))?;
            }
        }
        Ok(())
    }

    /// `rm -rf` of one path.
    fn remove(&mut self, path: &str, io: &Io) {
        let full = normal(&self.path(path));
        if self.files.stat(&full, false).is_some() && !self.files.remove(&full) {
            self.fail(io, 1, format!("rm: cannot remove '{path}': Read-only file system"));
        }
    }

    /// The commands of git that we do ourselves. Each other form is refused.
    fn git(&mut self, rest: &[&str], io: &Io) -> R<()> {
        let is_hash =
            |name: &str| name.len() >= 7 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
        match *rest {
            ["worktree", "prune"] => self.status = 0,
            ["worktree", "add", "--detach", folder, commit] if is_hash(commit) => {
                match self.files.add(&normal(&self.path(folder)), commit) {
                    Ok(subject) => {
                        io.out.write(
                            format!("HEAD is now at {} {subject}\n", &commit[..7]).as_bytes(),
                        );
                        self.status = 0;
                    }
                    Err(why) => self.fail(io, 128, format!("fatal: {why}")),
                }
            }
            ["worktree", "remove", "--force", folder] | ["worktree", "remove", folder] => {
                self.status = 0;
                self.remove(folder, io);
            }
            ["fetch", "origin", commit] if is_hash(commit) => match (self.fetch)(commit) {
                Ok(()) => self.status = 0,
                Err(why) => self.fail(io, 128, why),
            },
            _ => refuse(
                format!("`git {}`", rest.join(" ")),
                "only `git worktree add --detach <folder> <hash of a commit>`, `git worktree prune` and `git fetch origin <hash of a commit>` work",
            )?,
        }
        Ok(())
    }

    fn test(&self, a: &[&str]) -> R<bool> {
        let num = |s: &str| {
            s.trim().parse::<i64>().or_else(|_| {
                refuse(format!("`[`: {s} is not a number"), "compare text with = and !=")
            })
        };
        Ok(match a {
            [] => false,
            [x] => !x.is_empty(),
            ["!", rest @ ..] if rest.len() < 4 => !self.test(rest)?,
            ["-n", x] => !x.is_empty(),
            ["-z", x] => x.is_empty(),
            [op @ ("-e" | "-f" | "-d" | "-s" | "-L" | "-h" | "-r"), p] => {
                let s = if p.is_empty() {
                    None
                } else {
                    self.files.stat(&self.path(p), !matches!(*op, "-L" | "-h"))
                };
                match *op {
                    "-f" => matches!(s, Some(Is::File(_))),
                    "-d" => s == Some(Is::Dir),
                    "-s" => s.is_some_and(|s| s != Is::File(0)),
                    "-L" | "-h" => s == Some(Is::Link),
                    _ => s.is_some(),
                }
            }
            [x, "=" | "==", y] => x == y,
            [x, "!=", y] => x != y,
            [x, "-eq", y] => num(x)? == num(y)?,
            [x, "-ne", y] => num(x)? != num(y)?,
            [x, "-lt", y] => num(x)? < num(y)?,
            [x, "-le", y] => num(x)? <= num(y)?,
            [x, "-gt", y] => num(x)? > num(y)?,
            [x, "-ge", y] => num(x)? >= num(y)?,
            _ => refuse(
                format!("`[ {} ]`", a.join(" ")),
                "use one test for each `[ ]`, and join them with && or ||",
            )?,
        })
    }

    fn output(&mut self, l: &List, io: &Io) -> R<String> {
        let (mut sub, out) = (self.clone(), Sink::buf());
        sub.list(l, &Io { stdin: io.stdin.clone(), out: out.clone(), err: io.err.clone() })?;
        self.status = sub.status;
        let Ok(mut s) = String::from_utf8(out.take()) else {
            return Ok(refuse(
                "an output that is not UTF-8 in `$(...)`",
                "send it through a pipe",
            )?);
        };
        s.retain(|c| c != '\0');
        while s.ends_with('\n') {
            s.pop();
        }
        Ok(s)
    }

    /// A word with no splits and no `*`: the value of a variable.
    fn text(&mut self, w: &Word, io: &Io) -> R<String> {
        let mut out = String::new();
        for p in w {
            out += &self.value(p, io)?;
        }
        Ok(out)
    }

    fn value(&mut self, p: &Piece, io: &Io) -> R<String> {
        Ok(match p {
            Piece::Text(t, _) => t.clone(),
            Piece::Home => self.home.clone(),
            Piece::Status => self.status.to_string(),
            Piece::Var(n, _) => match &**n {
                "HOME" => self.home.clone(),
                "PWD" => self.cwd.clone(),
                n => self.vars.get(n).cloned().unwrap_or_default(),
            },
            Piece::Output(l, _) => self.output(l, io)?,
        })
    }

    fn fields(&mut self, words: &[Word], io: &Io) -> R<Vec<String>> {
        let mut out = vec![];
        for w in words {
            let mut done: Vec<Field> = vec![];
            let mut cur: Option<Field> = None;
            for p in w {
                let v = self.value(p, io)?;
                let add = |cur: &mut Option<Field>, t: &str, q: bool| {
                    cur.get_or_insert_default().extend(t.chars().map(|c| (c, q)))
                };
                match p {
                    Piece::Var(_, false) | Piece::Output(_, false) => {
                        if v.contains('\\') && v.contains(['*', '?', '[']) {
                            refuse(
                                "a variable or `$(...)` with both `\\` and `*`, `?` or `[`, and no quotes",
                                "put it in \"...\"",
                            )?
                        }
                        let white = |c| matches!(c, ' ' | '\t' | '\n');
                        if v.starts_with(white) {
                            done.extend(cur.take());
                        }
                        let mut it = v.split(white).filter(|s| !s.is_empty()).peekable();
                        while let Some(s) = it.next() {
                            add(&mut cur, s, false);
                            if it.peek().is_some() {
                                done.extend(cur.take());
                            }
                        }
                        if v.ends_with(white) {
                            done.extend(cur.take());
                        }
                    }
                    Piece::Text(_, false) => {
                        if !v.is_empty() {
                            add(&mut cur, &v, false)
                        }
                    }
                    _ => add(&mut cur, &v, true),
                }
            }
            done.extend(cur);
            for f in done {
                self.glob(f, &mut out)?;
            }
        }
        Ok(out)
    }

    fn glob(&self, f: Field, out: &mut Vec<String>) -> R<()> {
        let active = |f: &[(char, bool)]| f.iter().any(|c| matches!(c, ('*' | '?' | '[', false)));
        let text = |f: &[(char, bool)]| f.iter().map(|c| c.0).collect::<String>();
        if !active(&f) {
            out.push(text(&f));
            return Ok(());
        }
        let parts: Vec<&[(char, bool)]> = f.split(|c| c.0 == '/').collect();
        let mut found = vec![String::new()];
        for (i, part) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            let mut next = vec![];
            for base in found {
                if !active(part) {
                    let p = base + &text(part);
                    if last {
                        if self.files.stat(&self.path(&p), false).is_some()
                            && (!p.ends_with('/')
                                || self.files.stat(&self.path(&p), true) == Some(Is::Dir))
                        {
                            next.push(p);
                        }
                    } else {
                        next.push(p + "/");
                    }
                    continue;
                }
                for n in self.files.list(&self.path(&base)) {
                    if n.starts_with('.') && part.first().map(|c| c.0) != Some('.') {
                        continue;
                    }
                    let chars: Vec<char> = n.chars().collect();
                    if !matches(part, &chars)? {
                        continue;
                    }
                    let p = format!("{base}{n}");
                    if last {
                        next.push(p);
                    } else if self.files.stat(&self.path(&p), true) == Some(Is::Dir) {
                        next.push(p + "/");
                    }
                }
            }
            found = next;
        }
        if found.is_empty() {
            out.push(text(&f));
        } else {
            found.sort();
            out.extend(found);
        }
        Ok(())
    }
}

fn matches(p: &[(char, bool)], s: &[char]) -> R<bool> {
    Ok(match p.split_first() {
        None => s.is_empty(),
        Some((('*', false), rest)) => {
            for i in 0..=s.len() {
                if matches(rest, &s[i..])? {
                    return Ok(true);
                }
            }
            false
        }
        Some((('?', false), rest)) => !s.is_empty() && matches(rest, &s[1..])?,
        Some((('[', false), rest)) => {
            let not = matches!(rest.first(), Some(('!' | '^', false)));
            let set = &rest[not as usize..];
            // A `]` that is first is a character of the set.
            let Some(end) = set.iter().skip(1).position(|c| *c == (']', false)).map(|i| i + 1)
            else {
                return Ok(s.first() == Some(&'[') && matches(rest, &s[1..])?);
            };
            let (set, rest) = (&set[..end], &set[end + 1..]);
            if set.contains(&('[', false)) {
                refuse("`[[:class:]]` in a file name", "write the characters, as in [a-z]")?
            }
            let Some(&c) = s.first() else { return Ok(false) };
            let (mut i, mut hit) = (0, false);
            while i < set.len() {
                if i + 2 < set.len() && set[i + 1] == ('-', false) {
                    hit |= (set[i].0..=set[i + 2].0).contains(&c);
                    i += 3
                } else {
                    hit |= set[i].0 == c;
                    i += 1
                }
            }
            hit != not && matches(rest, &s[1..])?
        }
        Some(((c, _), rest)) => s.first() == Some(c) && matches(rest, &s[1..])?,
    })
}

fn echo(a: &[&str]) -> R<String> {
    let (mut i, mut line, mut esc) = (0, true, false);
    while i < a.len()
        && a[i].len() > 1
        && a[i].starts_with('-')
        && a[i][1..].chars().all(|c| matches!(c, 'n' | 'e' | 'E'))
    {
        for c in a[i].chars() {
            match c {
                'n' => line = false,
                'e' => esc = true,
                'E' => esc = false,
                _ => {}
            }
        }
        i += 1;
    }
    let mut s = a[i..].join(" ");
    if esc && s.contains('\\') {
        let (mut o, mut it) = (String::new(), s.chars());
        while let Some(c) = it.next() {
            o.push(if c != '\\' {
                c
            } else {
                match it.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('\\') => '\\',
                    _ => refuse("this escape in `echo -e`", "use \\n, \\t or \\\\")?,
                }
            });
        }
        s = o;
    }
    if line {
        s.push('\n');
    }
    Ok(s)
}
