//! The files of a conversation, in a tree in memory: the checkout of the repository, and a folder for each `git worktree add`. A
//! program reads the bytes of a file from git when it opens it, and it can change nothing.
//!
//! Each checkout has a folder `.git` that is made here, so that the history ends at its commit: the branch `main` is the commit, and
//! there is no other name. Only its objects are those of the clone on the disk.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gix::object::tree::EntryKind;

pub type Res<T> = Result<T, u16>;

/// The numbers of the errors of WASI preview 1.
pub mod e {
    pub const BADF: u16 = 8;
    pub const EXIST: u16 = 20;
    pub const FAULT: u16 = 21;
    pub const FBIG: u16 = 22;
    pub const ILSEQ: u16 = 25;
    pub const INVAL: u16 = 28;
    pub const IO: u16 = 29;
    pub const ISDIR: u16 = 31;
    pub const LOOP: u16 = 32;
    pub const NOENT: u16 = 44;
    pub const NOTDIR: u16 = 54;
    pub const NOTSUP: u16 = 58;
    pub const ROFS: u16 = 69;
    pub const SPIPE: u16 = 70;
}

/// The files of a folder.
type Folder = BTreeMap<String, Arc<Node>>;

#[derive(Clone)]
pub struct Node {
    pub ino: u64,
    pub time: u64,
    pub kind: Kind,
}

#[derive(Clone)]
pub enum Kind {
    Dir(Folder),
    /// A file of the commit, and its size when a program asked for it.
    Blob(gix::ObjectId, OnceLock<u64>),
    /// A file of `.git` that we made.
    Made(Arc<Vec<u8>>),
    Link(String),
    /// A file or a folder of the disk, in `.git/objects`.
    Host(PathBuf),
    Null,
}

/// The bytes of an open file.
#[derive(Clone)]
pub enum Data {
    Fixed(Arc<Vec<u8>>),
    Host(Arc<File>),
    Null,
}

/// What is at a path.
#[derive(Clone, Copy, PartialEq)]
pub enum Is {
    File(u64),
    Dir,
    Link,
}

/// What a path is, after its links.
pub struct Found {
    pub path: Vec<String>,
    pub node: Option<Arc<Node>>,
}

pub struct Vfs {
    repo: gix::ThreadSafeRepository,
    root: RwLock<Root>,
}

struct Root {
    node: Arc<Node>,
    /// The folders that `git worktree add` made.
    added: Vec<Vec<String>>,
}

fn node(time: u64, kind: Kind) -> Arc<Node> {
    static INO: AtomicU64 = AtomicU64::new(2);
    Arc::new(Node { ino: INO.fetch_add(1, Ordering::Relaxed), time, kind })
}

fn folder<const N: usize>(time: u64, files: [(&str, Arc<Node>); N]) -> Arc<Node> {
    node(time, Kind::Dir(files.map(|(name, node)| (name.to_owned(), node)).into()))
}

impl Vfs {
    /// A checkout of `commit` at `/repo`, with `/tmp` and `/dev/null`.
    pub fn open(clone: &Path, commit: &str) -> Result<Self, String> {
        let repo = gix::open(clone)
            .map_err(|error| format!("Cannot open {}: {error}", clone.display()))?;
        let (checkout, _) = checkout(&repo, commit)?;
        let files = [
            ("repo", checkout),
            ("tmp", folder(now(), [])),
            ("dev", folder(now(), [("null", node(now(), Kind::Null))])),
        ];
        let root = Root { node: folder(now(), files), added: vec![] };
        Ok(Self { repo: repo.into_sync(), root: RwLock::new(root) })
    }

    /// Makes a checkout of a commit at the absolute path `to`. It gives the first line of the message of the commit.
    pub fn add(&self, to: &str, commit: &str) -> Result<String, String> {
        let (checkout, subject) = checkout(&self.repo.to_thread_local(), commit)?;
        let path: Vec<String> =
            to.split('/').filter(|name| !name.is_empty()).map(Into::into).collect();
        let (name, above) = path.split_last().ok_or("no folder")?;
        let mut root = self.root.write().unwrap();
        let mut at = &mut root.node;
        for name in above {
            let Kind::Dir(files) = &mut Arc::make_mut(at).kind else {
                return Err(format!("could not create the folder {to}"));
            };
            at = files.entry(name.clone()).or_insert_with(|| folder(now(), []));
        }
        let Kind::Dir(files) = &mut Arc::make_mut(at).kind else {
            return Err(format!("could not create the folder {to}"));
        };
        if files.contains_key(name) {
            return Err(format!("'{to}' already exists"));
        }
        files.insert(name.clone(), checkout);
        root.added.push(path);
        Ok(subject)
    }

    /// Removes the absolute path when `add` made it, or made a folder in it. `false`: it cannot change.
    pub fn remove(&self, path: &str) -> bool {
        let path: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
        let is_here = |one: &Vec<String>| {
            one.len() >= path.len() && one.iter().zip(&path).all(|(one, other)| one == other)
        };
        let mut root = self.root.write().unwrap();
        let before = root.added.len();
        root.added.retain(|one| !is_here(one));
        let is_gone = root.added.len() < before;
        let Some((name, above)) = path.split_last().filter(|_| is_gone) else { return false };
        let mut at = &mut root.node;
        for name in above {
            let Kind::Dir(files) = &mut Arc::make_mut(at).kind else { return false };
            let Some(next) = files.get_mut(*name) else { return false };
            at = next;
        }
        let Kind::Dir(files) = &mut Arc::make_mut(at).kind else { return false };
        files.remove(*name).is_some()
    }

    /// Walks a path from a folder. With `follow`, the last name can be a link too.
    pub fn find(&self, from: &[String], path: &str, follow: bool) -> Res<Found> {
        let root = self.root.read().unwrap().node.clone();
        let mut at: Vec<(String, Arc<Node>)> = vec![];
        let mut todo: Vec<String> = path.split('/').rev().map(Into::into).collect();
        if !path.starts_with('/') {
            todo.extend(from.iter().rev().cloned());
        }
        // `a/` is a folder: its link is followed.
        let slash = path.ends_with('/');
        let mut links = 0;
        while let Some(name) = todo.pop() {
            let here = at.last().map_or(&root, |(_, node)| node);
            if !is_dir(here) {
                return Err(e::NOTDIR);
            }
            if matches!(&*name, "" | ".") {
                continue;
            }
            if name == ".." {
                at.pop();
                continue;
            }
            let Some(next) = child(here, &name) else {
                if !todo.iter().all(String::is_empty) {
                    return Err(e::NOENT);
                }
                let path = at.into_iter().map(|(name, _)| name).chain([name]).collect();
                return Ok(Found { path, node: None });
            };
            if let Kind::Link(to) = &next.kind
                && (follow || slash || !todo.is_empty())
            {
                links += 1;
                if links > 40 {
                    return Err(e::LOOP);
                }
                if to.starts_with('/') {
                    at.clear();
                }
                todo.extend(to.split('/').rev().map(Into::into));
                continue;
            }
            at.push((name, next));
        }
        let node = at.last().map_or(&root, |(_, node)| node).clone();
        Ok(Found { path: at.into_iter().map(|(name, _)| name).collect(), node: Some(node) })
    }

    pub fn get(&self, from: &[String], path: &str, follow: bool) -> Res<Arc<Node>> {
        self.find(from, path, follow)?.node.ok_or(e::NOENT)
    }

    pub fn size(&self, node: &Node) -> u64 {
        match &node.kind {
            Kind::Blob(id, size) => *size.get_or_init(|| {
                self.repo.to_thread_local().find_header(*id).map_or(0, |header| header.size())
            }),
            Kind::Made(bytes) => bytes.len() as u64,
            Kind::Link(to) => to.len() as u64,
            Kind::Host(path) => path.metadata().map_or(0, |about| about.len()),
            Kind::Dir(_) => 4096,
            Kind::Null => 0,
        }
    }

    pub fn open_file(&self, node: &Node) -> Res<Data> {
        Ok(match &node.kind {
            Kind::Blob(id, _) => {
                let repo = self.repo.to_thread_local();
                let object = repo.find_object(*id).map_err(|_| e::IO)?;
                Data::Fixed(Arc::new(object.detach().data))
            }
            Kind::Made(bytes) => Data::Fixed(bytes.clone()),
            Kind::Host(path) => Data::Host(Arc::new(File::open(path).map_err(|_| e::IO)?)),
            Kind::Null => Data::Null,
            Kind::Dir(_) | Kind::Link(_) => return Err(e::ISDIR),
        })
    }

    /// What is at an absolute path. `follow`: of a link, what it points to.
    pub fn stat(&self, path: &str, follow: bool) -> Option<Is> {
        let node = self.get(&[], path, follow).ok()?;
        Some(match &node.kind {
            _ if is_dir(&node) => Is::Dir,
            Kind::Link(_) => Is::Link,
            _ => Is::File(self.size(&node)),
        })
    }

    pub fn list(&self, path: &str) -> Vec<String> {
        let names = |node: Arc<Node>| entries(&node).into_iter().map(|(name, _)| name).collect();
        self.get(&[], path, true).map(names).unwrap_or_default()
    }

    /// The bytes of a file for `<`.
    pub fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        match self.open_file(&*self.get(&[], path, true).ok()?).ok()? {
            Data::Fixed(bytes) => Some(bytes.to_vec()),
            Data::Null => Some(vec![]),
            Data::Host(file) => {
                let mut bytes = vec![];
                std::io::Read::read_to_end(&mut &*file, &mut bytes).ok()?;
                Some(bytes)
            }
        }
    }
}

/// The time now, in nanoseconds.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u64)
}

/// The files and the history of a commit, and the first line of its message.
fn checkout(git: &gix::Repository, commit: &str) -> Result<(Arc<Node>, String), String> {
    let wrong = |error: &dyn std::fmt::Display| format!("cannot read the commit {commit}: {error}");
    let id = git.rev_parse_single(commit).map_err(|error| wrong(&error))?;
    let object = id.object().map_err(|error| wrong(&error))?;
    let commit = object.peel_to_commit().map_err(|error| wrong(&error))?;
    let tree = commit.tree().map_err(|error| wrong(&error))?;
    let mut index = vec![];
    git.index_from_tree(&tree.id)
        .map_err(|error| wrong(&error))?
        .write_to(&mut index, gix::index::write::Options::default())
        .map_err(|error| wrong(&error))?;
    // As in a checkout of now.
    let time = now();
    let mut files = files(&tree, time)?;
    files.insert(".git".to_owned(), git_folder(git, &commit.id.to_string(), index, time));
    let message = commit.message_raw_sloppy().to_string();
    let subject = message.lines().next().unwrap_or_default().to_owned();
    Ok((node(time, Kind::Dir(files)), subject))
}

/// The files of a folder of the commit.
fn files(tree: &gix::Tree<'_>, time: u64) -> Result<Folder, String> {
    let mut all = Folder::new();
    for entry in tree.iter() {
        let entry = entry.map_err(|error| error.to_string())?;
        let object = || entry.object().map_err(|error| error.to_string());
        let kind = match entry.mode().kind() {
            EntryKind::Tree => Kind::Dir(files(&object()?.into_tree(), time)?),
            EntryKind::Link => Kind::Link(String::from_utf8_lossy(&object()?.data).into_owned()),
            EntryKind::Commit => Kind::Dir(Folder::new()),
            EntryKind::Blob | EntryKind::BlobExecutable => {
                Kind::Blob(entry.object_id(), OnceLock::new())
            }
        };
        all.insert(entry.filename().to_string(), node(time, kind));
    }
    Ok(all)
}

/// A folder `.git` in which the commit is the newest one.
fn git_folder(git: &gix::Repository, commit: &str, index: Vec<u8>, time: u64) -> Arc<Node> {
    let made = |bytes: Vec<u8>| node(time, Kind::Made(Arc::new(bytes)));
    let branch = || folder(time, [("main", made(format!("{commit}\n").into_bytes()))]);
    let config = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n";
    folder(
        time,
        [
            ("HEAD", made(b"ref: refs/heads/main\n".to_vec())),
            ("config", made(config.into())),
            ("index", made(index)),
            ("objects", node(time, Kind::Host(git.common_dir().join("objects")))),
            (
                "refs",
                folder(
                    time,
                    [("heads", branch()), ("remotes", folder(time, [("origin", branch())]))],
                ),
            ),
        ],
    )
}

pub fn is_dir(node: &Node) -> bool {
    match &node.kind {
        Kind::Dir(_) => true,
        Kind::Host(path) => path.is_dir(),
        _ => false,
    }
}

fn host(path: PathBuf) -> Option<Arc<Node>> {
    let about = path.symlink_metadata().ok()?;
    // A link of the disk is a link in our tree, so it cannot get to a file outside of it.
    let kind = if about.is_symlink() {
        Kind::Link(std::fs::read_link(&path).ok()?.to_str()?.into())
    } else {
        Kind::Host(path)
    };
    let time = (about.mtime() * 1_000_000_000 + about.mtime_nsec()) as u64;
    Some(Arc::new(Node { ino: about.ino() | 1 << 48, time, kind }))
}

fn child(node: &Node, name: &str) -> Option<Arc<Node>> {
    match &node.kind {
        Kind::Dir(files) => files.get(name).cloned(),
        Kind::Host(path) => host(path.join(name)),
        _ => None,
    }
}

pub fn entries(node: &Node) -> Vec<(String, Arc<Node>)> {
    match &node.kind {
        Kind::Dir(files) => files.iter().map(|(name, node)| (name.clone(), node.clone())).collect(),
        Kind::Host(path) => {
            let entry = |entry: std::io::Result<std::fs::DirEntry>| {
                let entry = entry.ok()?;
                Some((entry.file_name().into_string().ok()?, host(entry.path())?))
            };
            let mut all: Vec<_> =
                std::fs::read_dir(path).into_iter().flatten().filter_map(entry).collect();
            all.sort_by(|(one, _), (two, _)| one.cmp(two));
            all
        }
        _ => vec![],
    }
}
