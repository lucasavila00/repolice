//! Our answers to the calls of WASI preview 1, over the files of `vfs.rs`. There is no other way out of a program: no network, no
//! process, no write, and only the environment that we give.

use std::collections::BTreeMap;
use std::os::unix::fs::FileExt as _;
use std::sync::Arc;

use wasmtime::{Caller, Extern, Linker, StoreLimits};

use super::io::{Input, Io, Sink};
use super::vfs::{Data, Kind, Node, Res as R, Vfs, e, entries, is_dir, now};

/// The program called `exit`.
#[derive(Debug)]
pub struct Exit(pub i32);
impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "exit {}", self.0)
    }
}
impl std::error::Error for Exit {}

enum Fd {
    In(Input),
    Out(Sink),
    Dir { path: Vec<String>, node: Arc<Node>, list: Vec<(String, Arc<Node>)> },
    File { node: Arc<Node>, data: Data, pos: u64 },
}

pub struct State {
    vfs: Arc<Vfs>,
    args: Vec<u8>,
    argn: Vec<u32>,
    env: Vec<u8>,
    envn: Vec<u32>,
    fds: BTreeMap<u32, Fd>,
    pub limits: StoreLimits,
    /// A program wrote too much.
    pub is_full: bool,
}

impl State {
    pub fn new(
        vfs: Arc<Vfs>,
        args: &[String],
        env: &[(&str, &str)],
        io: Io,
        limits: StoreLimits,
    ) -> State {
        let pack = |v: Vec<String>| {
            let (mut b, mut n) = (vec![], vec![]);
            for s in v {
                n.push(b.len() as u32);
                b.extend(s.bytes());
                b.push(0);
            }
            (b, n)
        };
        let ((args, argn), (env, envn)) =
            (pack(args.to_vec()), pack(env.iter().map(|(k, v)| format!("{k}={v}")).collect()));
        let root = vfs.get(&[], "/", true).unwrap();
        // 3 is the one folder that the program gets: the root of the task.
        let fds = BTreeMap::from([
            (0, Fd::In(io.stdin)),
            (1, Fd::Out(io.out)),
            (2, Fd::Out(io.err)),
            (3, Fd::Dir { path: vec![], node: root, list: vec![] }),
        ]);
        State { vfs, args, argn, env, envn, fds, limits, is_full: false }
    }
    fn fd(&mut self, fd: i32) -> R<&mut Fd> {
        self.fds.get_mut(&(fd as u32)).ok_or(e::BADF)
    }
    fn dir(&self, fd: i32) -> R<&[String]> {
        match self.fds.get(&(fd as u32)) {
            Some(Fd::Dir { path, .. }) => Ok(path),
            Some(_) => Err(e::NOTDIR),
            None => Err(e::BADF),
        }
    }
    fn add(&mut self, f: Fd) -> i32 {
        let n = (3..).find(|n| !self.fds.contains_key(n)).unwrap();
        self.fds.insert(n, f);
        n as i32
    }
}

type C<'a, 'b> = &'a mut Caller<'b, State>;

/// The memory of the program.
struct Mem<'a>(&'a mut [u8]);
impl Mem<'_> {
    fn get(&self, p: i32, n: usize) -> R<&[u8]> {
        self.0.get(p as u32 as usize..).and_then(|m| m.get(..n)).ok_or(e::FAULT)
    }
    fn put(&mut self, p: i32, b: &[u8]) -> R<()> {
        self.0
            .get_mut(p as u32 as usize..)
            .and_then(|m| m.get_mut(..b.len()))
            .ok_or(e::FAULT)?
            .copy_from_slice(b);
        Ok(())
    }
    fn u32(&self, p: i32) -> R<u32> {
        Ok(u32::from_le_bytes(self.get(p, 4)?.try_into().unwrap()))
    }
    fn text(&self, p: i32, n: i32) -> R<String> {
        String::from_utf8(self.get(p, n as u32 as usize)?.to_vec()).map_err(|_| e::ILSEQ)
    }
    /// The parts of a read or write: (place, length).
    fn parts(&self, p: i32, n: i32) -> R<Vec<(i32, usize)>> {
        (0..n)
            .map(|i| Ok((self.u32(p + i * 8)? as i32, self.u32(p + i * 8 + 4)? as usize)))
            .collect()
    }
}

fn split<'a>(c: C<'a, '_>) -> (Mem<'a>, &'a mut State) {
    let Some(Extern::Memory(m)) = c.get_export("memory") else {
        panic!("a program with no memory")
    };
    let (m, s) = m.data_and_store_mut(c);
    (Mem(m), s)
}

const DIR: u8 = 3;
const FILE: u8 = 4;
const CHAR: u8 = 2;
/// WASI has no number for a pipe: a socket is the nearest thing that programs read as one.
const PIPE: u8 = 6;
fn kind(n: &Node) -> u8 {
    match &n.kind {
        Kind::Link(_) => 7,
        Kind::Null => CHAR,
        _ if is_dir(n) => DIR,
        _ => FILE,
    }
}

fn stat(s: &State, n: Option<&Node>, t: u8) -> [u8; 64] {
    let mut b = [0; 64];
    b[16] = n.map_or(t, kind);
    if let Some(n) = n {
        b[0] = 1;
        b[24] = 1;
        for (at, v) in [(8, n.ino), (32, s.vfs.size(n)), (40, n.time), (48, n.time), (56, n.time)] {
            b[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
    }
    b
}

/// Reads from a place of a file.
fn read_at(data: &Data, buf: &mut [u8], pos: u64) -> R<usize> {
    Ok(match data {
        Data::Fixed(bytes) => {
            let bytes = bytes.get(pos as usize..).unwrap_or(&[]);
            let most = bytes.len().min(buf.len());
            buf[..most].copy_from_slice(&bytes[..most]);
            most
        }
        Data::Host(file) => file.read_at(buf, pos).map_err(|_| e::IO)?,
        Data::Null => 0,
    })
}

fn len(data: &Data) -> u64 {
    match data {
        Data::Fixed(bytes) => bytes.len() as u64,
        Data::Host(file) => file.metadata().map_or(0, |about| about.len()),
        Data::Null => 0,
    }
}

fn read(c: C, fd: i32, parts: i32, n: i32, at: Option<i64>, out: i32) -> R<()> {
    let (mut m, s) = split(c);
    let mut total = 0;
    for (p, n) in m.parts(parts, n)? {
        let buf = m.0.get_mut(p as u32 as usize..).and_then(|m| m.get_mut(..n)).ok_or(e::FAULT)?;
        let got = match s.fd(fd)? {
            Fd::In(_) if at.is_some() => return Err(e::SPIPE),
            Fd::In(input) => input.read(buf),
            Fd::File { data, pos, .. } => match at {
                Some(a) => read_at(data, buf, a as u64 + total as u64)?,
                None => {
                    let n = read_at(data, buf, *pos)?;
                    *pos += n as u64;
                    n
                }
            },
            Fd::Dir { .. } => return Err(e::ISDIR),
            Fd::Out(_) => return Err(e::BADF),
        };
        total += got;
        if got < n {
            break;
        }
    }
    m.put(out, &(total as u32).to_le_bytes())
}

fn write(c: C, fd: i32, parts: i32, n: i32, out: i32) -> R<()> {
    let (mut m, s) = split(c);
    let mut total = 0;
    for (p, n) in m.parts(parts, n)? {
        let b = m.get(p, n)?;
        match s.fd(fd)? {
            Fd::Out(o) => {
                if !o.write(b) {
                    s.is_full = true;
                    return Err(e::FBIG);
                }
            }
            Fd::File { data: Data::Null, .. } => {}
            _ => return Err(e::BADF),
        }
        total += n;
    }
    m.put(out, &(total as u32).to_le_bytes())
}

fn readdir(c: C, fd: i32, buf: i32, size: i32, cookie: i64, out: i32) -> R<()> {
    let (mut m, s) = split(c);
    let vfs = s.vfs.clone();
    let Fd::Dir { path, node, list } = s.fd(fd)? else { return Err(e::NOTDIR) };
    if cookie == 0 {
        let up = vfs.get(path, "..", true)?;
        *list = vec![(".".into(), node.clone()), ("..".into(), up)];
        list.extend(entries(&*vfs.get(path, ".", true)?));
    }
    let (mut b, size) = (vec![], size as u32 as usize);
    for (i, (name, n)) in list.iter().enumerate().skip(cookie as usize) {
        b.extend((i as u64 + 1).to_le_bytes());
        b.extend(n.ino.to_le_bytes());
        b.extend((name.len() as u32).to_le_bytes());
        b.extend([kind(n), 0, 0, 0]);
        b.extend(name.bytes());
        if b.len() >= size {
            b.truncate(size);
            break;
        }
    }
    m.put(buf, &b)?;
    m.put(out, &(b.len() as u32).to_le_bytes())
}

#[allow(clippy::too_many_arguments, reason = "WASI has these")]
fn open(c: C, fd: i32, look: i32, p: i32, n: i32, how: i32, rights: i64, out: i32) -> R<()> {
    let (mut m, s) = split(c);
    let (creat, dir, excl, trunc) = (how & 1 != 0, how & 2 != 0, how & 4 != 0, how & 8 != 0);
    let f = s.vfs.find(s.dir(fd)?, &m.text(p, n)?, look & 1 != 0 && !excl)?;
    let write = rights & 1 << 6 != 0;
    let fd = match &f.node {
        Some(_) if creat && excl => return Err(e::EXIST),
        Some(n) if matches!(n.kind, Kind::Link(_)) => return Err(e::LOOP),
        // The libraries ask for the right to write also when they open a folder to read it.
        Some(n) if is_dir(n) => {
            if creat || trunc {
                return Err(e::ISDIR);
            }
            Fd::Dir { path: f.path, node: n.clone(), list: vec![] }
        }
        Some(_) if dir => return Err(e::NOTDIR),
        None if !creat => return Err(e::NOENT),
        Some(n) if matches!(n.kind, Kind::Null) => {
            Fd::File { node: n.clone(), data: Data::Null, pos: 0 }
        }
        _ if write || creat || trunc => return Err(e::ROFS),
        Some(n) => Fd::File { node: n.clone(), data: s.vfs.open_file(n)?, pos: 0 },
        None => return Err(e::NOENT),
    };
    let fd = s.add(fd);
    m.put(out, &fd.to_le_bytes())
}

fn seek(c: C, fd: i32, by: i64, whence: i32, out: i32) -> R<()> {
    let (mut m, s) = split(c);
    let Fd::File { data, pos, .. } = s.fd(fd)? else { return Err(e::SPIPE) };
    let from = match whence {
        0 => 0,
        1 => *pos,
        2 => len(data),
        _ => return Err(e::INVAL),
    };
    *pos = from.checked_add_signed(by).ok_or(e::INVAL)?;
    m.put(out, &pos.to_le_bytes())
}

fn list(c: C, env: bool, ptrs: i32, buf: i32) -> R<()> {
    let (mut m, s) = split(c);
    let (b, n) = if env { (&s.env, &s.envn) } else { (&s.args, &s.argn) };
    for (i, o) in n.iter().enumerate() {
        m.put(ptrs + 4 * i as i32, &(buf as u32 + o).to_le_bytes())?;
    }
    m.put(buf, b)
}

/// All the events of a poll are ready: a file always is, and no program here must wait.
fn poll(c: C, subs: i32, events: i32, n: i32, out: i32) -> R<()> {
    let (mut m, _) = split(c);
    for i in 0..n {
        let (data, tag) = (m.get(subs + i * 48, 8)?.to_vec(), m.get(subs + i * 48 + 8, 1)?[0]);
        let mut b = [0; 32];
        b[..8].copy_from_slice(&data);
        b[10] = tag;
        b[16] = (tag != 0) as u8;
        m.put(events + i * 32, &b)?;
    }
    m.put(out, &n.to_le_bytes())
}

fn code(r: R<()>) -> i32 {
    r.map_or_else(i32::from, |()| 0)
}

pub fn add_to_linker(l: &mut Linker<State>) -> wasmtime::Result<()> {
    type Cl<'a> = Caller<'a, State>;
    macro_rules! on { ($($name:ident($c:ident $(, $a:ident: $t:ty)*) $body:expr;)*) => { $(
        #[allow(unused_mut, unused_variables, reason = "an answer can need none of them")]
        #[allow(clippy::redundant_closure_call, reason = "`?` needs a function")]
        l.func_wrap("wasi_snapshot_preview1", stringify!($name), |mut $c: Cl $(, $a: $t)*| -> i32 { let $c = &mut $c; code((|| $body)()) })?;
    )* } }
    on! {
        args_sizes_get(c, n: i32, b: i32) { let (mut m, s) = split(c); m.put(n, &(s.argn.len() as u32).to_le_bytes())?; m.put(b, &(s.args.len() as u32).to_le_bytes()) };
        args_get(c, p: i32, b: i32) list(c, false, p, b);
        environ_sizes_get(c, n: i32, b: i32) { let (mut m, s) = split(c); m.put(n, &(s.envn.len() as u32).to_le_bytes())?; m.put(b, &(s.env.len() as u32).to_le_bytes()) };
        environ_get(c, p: i32, b: i32) list(c, true, p, b);
        clock_res_get(c, id: i32, out: i32) split(c).0.put(out, &1u64.to_le_bytes());
        clock_time_get(c, id: i32, precision: i64, out: i32) split(c).0.put(out, &now().to_le_bytes());
        random_get(c, p: i32, n: i32) {
            let (mut m, _) = split(c);
            let mut b = vec![0; n as u32 as usize];
            for x in b.chunks_mut(8) { let r = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0); let n = x.len(); x.copy_from_slice(&r.to_le_bytes()[..n]); }
            m.put(p, &b)
        };
        sched_yield(c) Ok(());
        poll_oneoff(c, subs: i32, events: i32, n: i32, out: i32) poll(c, subs, events, n, out);
        proc_raise(c, sig: i32) Err(e::NOTSUP);
        sock_accept(c, fd: i32, flags: i32, out: i32) Err(e::NOTSUP);
        sock_recv(c, fd: i32, a: i32, b: i32, d: i32, f: i32, g: i32) Err(e::NOTSUP);
        sock_send(c, fd: i32, a: i32, b: i32, d: i32, f: i32) Err(e::NOTSUP);
        sock_shutdown(c, fd: i32, how: i32) Err(e::NOTSUP);

        fd_prestat_get(c, fd: i32, out: i32) { let (mut m, _) = split(c); if fd != 3 { return Err(e::BADF); } m.put(out, &[0, 0, 0, 0, 1, 0, 0, 0]) };
        fd_prestat_dir_name(c, fd: i32, p: i32, n: i32) { let (mut m, _) = split(c); if fd != 3 { return Err(e::BADF); } m.put(p, b"/") };
        fd_advise(c, fd: i32, a: i64, b: i64, d: i32) Ok(());
        fd_allocate(c, fd: i32, a: i64, b: i64) Err(e::NOTSUP);
        fd_close(c, fd: i32) split(c).1.fds.remove(&(fd as u32)).map(|_| ()).ok_or(e::BADF);
        fd_sync(c, fd: i32) Ok(());
        fd_datasync(c, fd: i32) Ok(());
        fd_renumber(c, from: i32, to: i32) { let (_, s) = split(c); let f = s.fds.remove(&(from as u32)).ok_or(e::BADF)?; s.fds.insert(to as u32, f); Ok(()) };
        fd_fdstat_get(c, fd: i32, out: i32) {
            let (mut m, s) = split(c);
            let all = (1u64 << 30) - 1;
            let (t, rights) = match s.fd(fd)? {
                Fd::In(Input::Null) => (CHAR, all),
                Fd::In(_) | Fd::Out(_) => (PIPE, all & !(1 << 2 | 1 << 5)),
                Fd::Dir { .. } => (DIR, all),
                Fd::File { node, .. } => (kind(node), all),
            };
            let mut b = [0; 24];
            b[0] = t;
            b[8..16].copy_from_slice(&rights.to_le_bytes()); b[16..24].copy_from_slice(&rights.to_le_bytes());
            m.put(out, &b)
        };
        fd_fdstat_set_flags(c, fd: i32, flags: i32) Ok(());
        fd_fdstat_set_rights(c, fd: i32, a: i64, b: i64) Ok(());
        fd_filestat_get(c, fd: i32, out: i32) {
            let (mut m, s) = split(c);
            let (n, t) = match s.fd(fd)? { Fd::In(Input::Null) => (None, CHAR), Fd::In(_) | Fd::Out(_) => (None, PIPE), Fd::Dir { node, .. } | Fd::File { node, .. } => (Some(node.clone()), 0) };
            m.put(out, &stat(s, n.as_deref(), t))
        };
        fd_filestat_set_size(c, fd: i32, size: i64) Err(e::INVAL);
        fd_filestat_set_times(c, fd: i32, a: i64, b: i64, f: i32) Ok(());
        fd_read(c, fd: i32, p: i32, n: i32, out: i32) read(c, fd, p, n, None, out);
        fd_pread(c, fd: i32, p: i32, n: i32, at: i64, out: i32) read(c, fd, p, n, Some(at), out);
        fd_write(c, fd: i32, p: i32, n: i32, out: i32) write(c, fd, p, n, out);
        fd_pwrite(c, fd: i32, p: i32, n: i32, at: i64, out: i32) Err(e::ROFS);
        fd_seek(c, fd: i32, by: i64, whence: i32, out: i32) seek(c, fd, by, whence, out);
        fd_tell(c, fd: i32, out: i32) seek(c, fd, 0, 1, out);
        fd_readdir(c, fd: i32, b: i32, n: i32, cookie: i64, out: i32) readdir(c, fd, b, n, cookie, out);

        path_open(c, fd: i32, look: i32, p: i32, n: i32, how: i32, rights: i64, inherit: i64, flags: i32, out: i32) open(c, fd, look, p, n, how, rights, out);
        path_filestat_get(c, fd: i32, look: i32, p: i32, n: i32, out: i32) { let (mut m, s) = split(c); let n = s.vfs.get(s.dir(fd)?, &m.text(p, n)?, look & 1 != 0)?; m.put(out, &stat(s, Some(&n), 0)) };
        path_filestat_set_times(c, fd: i32, look: i32, p: i32, n: i32, a: i64, b: i64, f: i32) Err(e::ROFS);
        path_readlink(c, fd: i32, p: i32, n: i32, b: i32, size: i32, out: i32) {
            let (mut m, s) = split(c);
            let n = s.vfs.get(s.dir(fd)?, &m.text(p, n)?, false)?;
            let Kind::Link(t) = &n.kind else { return Err(e::INVAL) };
            let t = &t.as_bytes()[..t.len().min(size as u32 as usize)];
            m.put(b, t)?; m.put(out, &(t.len() as u32).to_le_bytes())
        };
        path_create_directory(c, fd: i32, p: i32, n: i32) Err(e::ROFS);
        path_remove_directory(c, fd: i32, p: i32, n: i32) Err(e::ROFS);
        path_unlink_file(c, fd: i32, p: i32, n: i32) Err(e::ROFS);
        path_rename(c, fd: i32, p: i32, n: i32, fd2: i32, p2: i32, n2: i32) Err(e::ROFS);
        path_symlink(c, p: i32, n: i32, fd: i32, p2: i32, n2: i32) Err(e::ROFS);
        path_link(c, fd: i32, look: i32, p: i32, n: i32, fd2: i32, p2: i32, n2: i32) Err(e::NOTSUP);
    }
    l.func_wrap("wasi_snapshot_preview1", "proc_exit", |code: i32| -> wasmtime::Result<()> {
        Err(Exit(code).into())
    })?;
    Ok(())
}
