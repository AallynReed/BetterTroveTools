//! The archive tree from `temp_tree.json`, flattened into rows for the virtual list, with the
//! web view's search and checkbox rules. Files are numbered depth first, child folders before
//! a folder's own files, so every folder and every "Files (n)" group is one id range and the
//! ids run in the order the rows are drawn.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

use serde::Deserialize;

#[derive(Deserialize)]
pub struct RawFolder {
    children: BTreeMap<String, RawFolder>,
    files: Vec<RawFile>,
}

#[derive(Deserialize)]
pub struct RawFile {
    name: String,
    size: u64,
    archive_index: u32,
    offset: u64,
    tfi_parent: String,
}

pub struct Folder {
    pub name: Box<str>,
    pub path: Box<str>,
    pub parent: u32,
    /// The root is 0; its children draw at the left edge.
    pub depth: u16,
    pub children: Vec<u32>,
    /// This folder's own files.
    pub files: Range<u32>,
    /// Every file below this folder.
    pub all: Range<u32>,
    pub dirs_total: u32,
}

pub struct File {
    pub name: Box<str>,
    pub folder: u32,
    pub size: u64,
    pub archive: u32,
    pub offset: u64,
    pub tfi: u32,
}

pub struct Tree {
    pub folders: Vec<Folder>,
    pub files: Vec<File>,
    pub tfis: Vec<Arc<str>>,
    pub total_bytes: u64,
    lower: String,
    lower_ends: Vec<u32>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tree({} folders, {} files)", self.folders.len(), self.files.len())
    }
}

pub const ROOT: u32 = 0;

impl Tree {
    pub fn parse(bytes: &[u8]) -> Result<Tree, String> {
        let raw: RawFolder = serde_json::from_slice(bytes).map_err(|e| format!("temp_tree.json: {e}"))?;
        Ok(Tree::build(raw))
    }

    pub fn build(raw: RawFolder) -> Tree {
        let mut tree = Tree { folders: Vec::new(), files: Vec::new(), tfis: Vec::new(), total_bytes: 0, lower: String::new(), lower_ends: Vec::new() };
        let mut tfi_ids = HashMap::new();
        tree.add(raw, String::new(), String::new(), u32::MAX, 0, &mut tfi_ids);
        for i in 0..tree.files.len() {
            let path = tree.path(i as u32);
            tree.lower.push_str(&path.to_lowercase());
            tree.lower_ends.push(tree.lower.len() as u32);
        }
        tree.lower.shrink_to_fit();
        tree
    }

    fn add(&mut self, raw: RawFolder, name: String, path: String, parent: u32, depth: u16, tfi_ids: &mut HashMap<String, u32>) -> (u32, u32) {
        let id = self.folders.len() as u32;
        let start = self.files.len() as u32;
        self.folders.push(Folder { name: name.into(), path: path.clone().into(), parent, depth, children: Vec::new(), files: 0..0, all: 0..0, dirs_total: 0 });
        let mut children = Vec::with_capacity(raw.children.len());
        let mut dirs = raw.children.len() as u32;
        for (child, node) in raw.children {
            let child_path = if path.is_empty() { child.clone() } else { format!("{path}/{child}") };
            let (cid, cdirs) = self.add(node, child, child_path, id, depth + 1, tfi_ids);
            children.push(cid);
            dirs += cdirs;
        }
        let direct = self.files.len() as u32;
        for f in raw.files {
            let next = tfi_ids.len() as u32;
            let tfi = *tfi_ids.entry(f.tfi_parent).or_insert_with_key(|k| {
                self.tfis.push(Arc::from(k.as_str()));
                next
            });
            self.total_bytes += f.size;
            self.files.push(File { name: f.name.into(), folder: id, size: f.size, archive: f.archive_index, offset: f.offset, tfi });
        }
        let end = self.files.len() as u32;
        let folder = &mut self.folders[id as usize];
        folder.children = children;
        folder.files = direct..end;
        folder.all = start..end;
        folder.dirs_total = dirs;
        (id, dirs)
    }

    /// The file's path inside the install, `/` separated, as the web's `fullPath`.
    pub fn path(&self, file: u32) -> String {
        let f = &self.files[file as usize];
        let dir = &self.folders[f.folder as usize].path;
        if dir.is_empty() {
            f.name.to_string()
        } else {
            format!("{dir}/{}", f.name)
        }
    }

    fn lower_path(&self, file: usize) -> &str {
        let start = if file == 0 { 0 } else { self.lower_ends[file - 1] as usize };
        &self.lower[start..self.lower_ends[file] as usize]
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Bytes of text held for search, for the load log.
    pub fn search_bytes(&self) -> usize {
        self.lower.len()
    }

    /// The web's search: at least 4 characters, matched anywhere in the lowercase path.
    pub fn search(&self, term: &str) -> Option<Filter> {
        let term = term.trim().to_lowercase();
        if term.chars().count() < MIN_SEARCH {
            return None;
        }
        let mut filter = Filter { files: Bits::new(self.files.len()), folders: vec![false; self.folders.len()], groups: vec![false; self.folders.len()], matches: Vec::new() };
        for i in 0..self.files.len() {
            if !self.lower_path(i).contains(&term) {
                continue;
            }
            filter.files.set(i as u32, true);
            filter.matches.push(i as u32);
            let mut folder = self.files[i].folder;
            filter.groups[folder as usize] = true;
            while folder != u32::MAX && !filter.folders[folder as usize] {
                filter.folders[folder as usize] = true;
                folder = self.folders[folder as usize].parent;
            }
        }
        Some(filter)
    }
}

pub const MIN_SEARCH: usize = 4;

/// What a search keeps: matching files, folders with a match below, groups with a direct match.
#[derive(Clone)]
pub struct Filter {
    pub files: Bits,
    pub folders: Vec<bool>,
    pub groups: Vec<bool>,
    /// Matching files in drawing order.
    pub matches: Vec<u32>,
}

impl std::fmt::Debug for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Filter({} matches)", self.matches.len())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Folder(u32),
    /// The "Files (n)" group of this folder.
    Group(u32),
    File(u32),
}

impl Row {
    pub fn depth(self, tree: &Tree) -> usize {
        match self {
            Row::Folder(id) => tree.folders[id as usize].depth.saturating_sub(1) as usize,
            Row::Group(id) => tree.folders[id as usize].depth as usize,
            Row::File(f) => tree.folders[tree.files[f as usize].folder as usize].depth as usize + 1,
        }
    }
}

/// Which folders and groups are open. Index is the folder id.
#[derive(Debug, Clone, Default)]
pub struct Open {
    pub folders: Vec<bool>,
    pub groups: Vec<bool>,
}

impl Open {
    pub fn new(tree: &Tree) -> Open {
        Open { folders: vec![false; tree.folders.len()], groups: vec![false; tree.folders.len()] }
    }

    /// A search opens every path to a match, and they stay open after it clears.
    pub fn reveal(&mut self, filter: &Filter) {
        for (open, has) in self.folders.iter_mut().zip(&filter.folders) {
            *open |= *has;
        }
        for (open, has) in self.groups.iter_mut().zip(&filter.groups) {
            *open |= *has;
        }
    }

    pub fn collapse_folders(&mut self) {
        self.folders.iter_mut().for_each(|o| *o = false);
    }
}

/// The rows to draw, top to bottom.
pub fn flatten(tree: &Tree, open: &Open, filter: Option<&Filter>) -> Vec<Row> {
    let mut rows = Vec::new();
    emit(tree, open, filter, ROOT, &mut rows);
    rows
}

fn emit(tree: &Tree, open: &Open, filter: Option<&Filter>, id: u32, rows: &mut Vec<Row>) {
    let folder = &tree.folders[id as usize];
    for &child in &folder.children {
        if filter.is_some_and(|f| !f.folders[child as usize]) {
            continue;
        }
        rows.push(Row::Folder(child));
        if open.folders[child as usize] {
            emit(tree, open, filter, child, rows);
        }
    }
    if folder.files.is_empty() || filter.is_some_and(|f| !f.groups[id as usize]) {
        return;
    }
    rows.push(Row::Group(id));
    if open.groups[id as usize] {
        for file in folder.files.clone() {
            if filter.is_none_or(|f| f.files.get(file)) {
                rows.push(Row::File(file));
            }
        }
    }
}

/// A fixed-size bit set over file ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bits {
    words: Vec<u64>,
    len: usize,
}

impl Bits {
    pub fn new(len: usize) -> Bits {
        Bits { words: vec![0; len.div_ceil(64)], len }
    }

    pub fn get(&self, i: u32) -> bool {
        self.words[i as usize / 64] >> (i % 64) & 1 == 1
    }

    pub fn set(&mut self, i: u32, on: bool) {
        let (w, b) = (i as usize / 64, i % 64);
        if on {
            self.words[w] |= 1 << b;
        } else {
            self.words[w] &= !(1 << b);
        }
    }

    pub fn set_range(&mut self, r: Range<u32>, on: bool) {
        let (mut i, end) = (r.start, r.end);
        while i < end {
            if i % 64 == 0 && i + 64 <= end {
                self.words[i as usize / 64] = if on { u64::MAX } else { 0 };
                i += 64;
            } else {
                self.set(i, on);
                i += 1;
            }
        }
    }

    pub fn count_range(&self, r: Range<u32>) -> u32 {
        let (mut i, end) = (r.start, r.end);
        let mut n = 0;
        while i < end {
            if i % 64 == 0 && i + 64 <= end {
                n += self.words[i as usize / 64].count_ones();
                i += 64;
            } else {
                n += self.get(i) as u32;
                i += 1;
            }
        }
        n
    }

    pub fn ones(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(w, &word)| {
            let mut bits = word;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let b = bits.trailing_zeros();
                bits &= bits - 1;
                Some(w as u32 * 64 + b)
            })
        })
    }
}

pub use crate::ui::widgets::Check;

/// The ticked files, with the count and size the extraction bar shows.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub bits: Bits,
    pub count: u32,
    pub bytes: u64,
}

impl Selection {
    pub fn new(tree: &Tree) -> Selection {
        Selection { bits: Bits::new(tree.files.len()), count: 0, bytes: 0 }
    }

    pub fn check(&self, r: Range<u32>) -> Check {
        let n = self.bits.count_range(r.clone());
        if n == 0 {
            Check::Off
        } else if n == r.len() as u32 {
            Check::On
        } else {
            Check::Some
        }
    }

    /// Ticking a folder or group: unless every file in it is ticked, tick them all.
    pub fn toggle_range(&mut self, tree: &Tree, r: Range<u32>) {
        let on = self.check(r.clone()) != Check::On;
        self.bits.set_range(r, on);
        self.recount(tree);
    }

    pub fn toggle_file(&mut self, tree: &Tree, file: u32) {
        let on = !self.bits.get(file);
        self.bits.set(file, on);
        self.recount(tree);
    }

    /// Select All: clears when everything is ticked, otherwise ticks everything.
    pub fn toggle_all(&mut self, tree: &Tree) {
        let all = self.count as usize == tree.files.len();
        self.bits.set_range(0..tree.files.len() as u32, !all);
        self.recount(tree);
    }

    /// Select Visible: ticks every match unless they all are, then unticks them.
    pub fn toggle_matches(&mut self, tree: &Tree, matches: &[u32]) {
        if matches.is_empty() {
            return;
        }
        let on = matches.iter().any(|&m| !self.bits.get(m));
        for &m in matches {
            self.bits.set(m, on);
        }
        self.recount(tree);
    }

    pub fn clear(&mut self) {
        self.bits = Bits::new(self.bits.len);
        self.count = 0;
        self.bytes = 0;
    }

    fn recount(&mut self, tree: &Tree) {
        let (mut count, mut bytes) = (0, 0);
        for i in self.bits.ones() {
            count += 1;
            bytes += tree.files[i as usize].size;
        }
        self.count = count;
        self.bytes = bytes;
    }
}

/// `formatTime`: whole minutes and seconds, minutes left out when zero.
pub fn format_time(total: i64, minutes: impl Fn(i64) -> String, seconds: impl Fn(i64) -> String) -> String {
    let (m, s) = (total / 60, total % 60);
    if m > 0 {
        format!("{} {}", minutes(m), seconds(s))
    } else {
        seconds(s)
    }
}

/// `timeSince`: which unit a span of `seconds` reads in, and how many of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since {
    Years(i64),
    Months(i64),
    Days(i64),
    Hours(i64),
    Minutes(i64),
    JustNow,
}

pub fn since(seconds: i64) -> Since {
    let s = seconds as f64;
    let steps: [(f64, fn(i64) -> Since); 5] = [(31_536_000.0, Since::Years), (2_592_000.0, Since::Months), (86_400.0, Since::Days), (3_600.0, Since::Hours), (60.0, Since::Minutes)];
    for (unit, make) in steps {
        if s / unit > 1.0 {
            return make((s / unit).floor() as i64);
        }
    }
    Since::JustNow
}

/// `"12.34 MB"` above a mebibyte, `"5.00 KB"` below, as the file rows read.
pub fn size_text(bytes: u64) -> String {
    if bytes > 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.2} KB", bytes as f64 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Tree {
        let json = r#"{"type":"folder","children":{
            "data":{"type":"folder","children":{
                "ui":{"type":"folder","children":{},"files":[
                    {"name":"dragon_icon.png","type":"file","size":2048,"archive_index":1,"offset":0,"hash":1,"tfi_parent":"C:\\T\\data\\index.tfi"},
                    {"name":"menu.swf","type":"file","size":4096,"archive_index":1,"offset":10,"hash":2,"tfi_parent":"C:\\T\\data\\index.tfi"}]}},
                "files":[{"name":"dragon.blueprint","type":"file","size":100,"archive_index":0,"offset":5,"hash":3,"tfi_parent":"C:\\T\\data\\index.tfi"}]},
            "audio":{"type":"folder","children":{},"files":[
                {"name":"theme.ogg","type":"file","size":3000000,"archive_index":2,"offset":0,"hash":4,"tfi_parent":"C:\\T\\audio\\index.tfi"}]}},
            "files":[{"name":"root.cfg","type":"file","size":10,"archive_index":0,"offset":0,"hash":5,"tfi_parent":"C:\\T\\index.tfi"}]}"#;
        Tree::parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn numbers_files_in_drawing_order() {
        let t = sample();
        let paths: Vec<String> = (0..t.files.len() as u32).map(|i| t.path(i)).collect();
        assert_eq!(paths, ["audio/theme.ogg", "data/ui/dragon_icon.png", "data/ui/menu.swf", "data/dragon.blueprint", "root.cfg"]);
        assert_eq!(t.tfis.len(), 3);
        let data = &t.folders[t.folders[0].children[1] as usize];
        assert_eq!((&*data.name, data.all.clone(), data.files.clone(), data.dirs_total), ("data", 1..4, 3..4, 1));
        assert_eq!(t.folders[0].dirs_total, 3);
        assert_eq!(t.total_bytes, 2048 + 4096 + 100 + 3_000_000 + 10);
    }

    #[test]
    fn flattens_only_open_folders() {
        let t = sample();
        let mut open = Open::new(&t);
        assert_eq!(flatten(&t, &open, None), [Row::Folder(1), Row::Folder(2), Row::Group(0)]);
        open.folders[2] = true;
        open.groups[2] = true;
        let rows = flatten(&t, &open, None);
        assert_eq!(rows, [Row::Folder(1), Row::Folder(2), Row::Folder(3), Row::Group(2), Row::File(3), Row::Group(0)]);
        assert_eq!(rows.iter().map(|r| r.depth(&t)).collect::<Vec<_>>(), [0, 0, 1, 1, 2, 0]);
    }

    #[test]
    fn search_needs_four_characters_and_reveals_matches() {
        let t = sample();
        assert!(t.search("dra").is_none());
        assert!(t.search("  dr  ").is_none());
        let f = t.search(" DRAGON ").unwrap();
        assert_eq!(f.matches, [1, 3]);
        let mut open = Open::new(&t);
        open.reveal(&f);
        let rows = flatten(&t, &open, Some(&f));
        assert_eq!(rows, [Row::Folder(2), Row::Folder(3), Row::Group(3), Row::File(1), Row::Group(2), Row::File(3)]);
        assert_eq!(flatten(&t, &open, None).len(), 9);
        let folder_hit = t.search("data/ui").unwrap();
        assert_eq!(folder_hit.matches, [1, 2]);
        open.collapse_folders();
        assert!(open.folders.iter().all(|o| !o));
        assert!(open.groups[3]);
    }

    #[test]
    fn checkboxes_follow_the_web() {
        let t = sample();
        let mut s = Selection::new(&t);
        let data = t.folders[2].all.clone();
        s.toggle_file(&t, 1);
        assert_eq!(s.check(data.clone()), Check::Some);
        s.toggle_range(&t, data.clone());
        assert_eq!((s.check(data.clone()), s.count, s.bytes), (Check::On, 3, 2048 + 4096 + 100));
        s.toggle_range(&t, data.clone());
        assert_eq!((s.check(data), s.count), (Check::Off, 0));

        s.toggle_all(&t);
        assert_eq!(s.count, 5);
        assert_eq!(s.bytes, t.total_bytes);
        s.toggle_file(&t, 0);
        s.toggle_all(&t);
        assert_eq!(s.count, 5);
        s.toggle_all(&t);
        assert_eq!(s.count, 0);

        s.toggle_file(&t, 1);
        s.toggle_matches(&t, &[1, 3]);
        assert_eq!(s.count, 2);
        s.toggle_matches(&t, &[1, 3]);
        assert_eq!(s.count, 0);
    }

    #[test]
    fn bit_ranges_cross_words() {
        let mut b = Bits::new(300);
        b.set_range(10..200, true);
        assert_eq!(b.count_range(0..300), 190);
        assert_eq!(b.count_range(60..130), 70);
        b.set_range(64..128, false);
        assert_eq!(b.count_range(0..300), 126);
        assert_eq!(b.ones().take(2).collect::<Vec<_>>(), [10, 11]);
        assert_eq!(b.ones().count(), 126);
        b.set_range(64..70, true);
        assert_eq!(b.count_range(64..128), 6);
    }

    #[test]
    fn rejects_a_tree_without_its_fields() {
        assert!(Tree::parse(br#"{"children":{}}"#).is_err());
    }

    #[test]
    fn time_texts() {
        let m = |n: i64| format!("{n} minutes");
        let s = |n: i64| format!("{n} seconds");
        assert_eq!(format_time(75, m, s), "1 minutes 15 seconds");
        assert_eq!(format_time(42, m, s), "42 seconds");
        assert_eq!(since(30), Since::JustNow);
        assert_eq!(since(60), Since::JustNow);
        assert_eq!(since(121), Since::Minutes(2));
        assert_eq!(since(3 * 86_400 + 5), Since::Days(3));
        assert_eq!(since(400 * 86_400), Since::Years(1));
        assert_eq!(size_text(2048), "2.00 KB");
        assert_eq!(size_text(3_000_000), "2.86 MB");
    }
}
