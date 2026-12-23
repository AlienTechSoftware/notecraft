//! The revision store container: header, file node lists, object spaces, objects and file data.
//! [MS-ONESTORE] sections 2.1 to 2.6.
//!
//! The reader walks what is reachable from the header and applies the current revision and its
//! dependencies in each object space. It does not verify CRCs or follow the free chunk list.

use std::collections::BTreeMap;

use crate::bytes::{Reader, slice};
use crate::error::{OneError, Result};
use crate::guid::{CompactId, ExtendedGuid, FILE_DATA_FOOTER, FILE_DATA_HEADER, FILE_FORMAT, FILE_TYPE_ONE, FILE_TYPE_TOC, Guid};
use crate::props::{PropertySet, Value, parse_object_prop_set};

const LIST_MAGIC: u64 = 0xA456_7AB1_F5F7_F4C4;
const LIST_FOOTER: u64 = 0x8BC2_15C3_8233_BA4B;
const HEADER_SIZE: u64 = 1024;
/// A `.one` file in the owner's backup folder reaches 160 MB. Anything past this is refused
/// rather than loaded into memory.
pub const MAX_FILE: u64 = 512 * 1024 * 1024;
/// Guards against a damaged file that points its lists at each other.
const MAX_FRAGMENTS: usize = 100_000;
const MAX_OBJECTS: usize = 4_000_000;

/// The parts of the 1024-byte header this reader uses. [MS-ONESTORE] 2.3.1.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub file_type: Guid,
    pub file: Guid,
    pub ancestor: Guid,
    pub transactions: u32,
    pub expected_length: u64,
    root_list: ChunkRef,
    transaction_log: ChunkRef,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkRef {
    stp: u64,
    cb: u64,
}

impl Header {
    /// The header of a file in the OneDrive packaging, which has no file node lists.
    pub(crate) fn packaged(file_type: Guid, file: Guid, ancestor: Guid, length: u64) -> Header {
        let none = ChunkRef { stp: 0, cb: 0 };
        Header { file_type, file, ancestor, transactions: 0, expected_length: length, root_list: none, transaction_log: none }
    }
}

impl ChunkRef {
    /// "Nil" (all pointer bits set) and "zero" both mean there is nothing there.
    fn is_empty(self, stp_bits: u32) -> bool {
        let nil = if stp_bits >= 64 { u64::MAX } else { (1u64 << stp_bits) - 1 };
        (self.stp == nil && self.cb == 0) || (self.stp == 0 && self.cb == 0)
    }
}

/// What an object holds: a property set, or a pointer to the bytes of an inserted file.
#[derive(Clone, Debug)]
pub enum ObjectData {
    Props(PropertySet),
    /// [MS-ONESTORE] 2.5.27. `reference` is `<ifndf>{GUID}` for data inside this file, or
    /// `<file>name.onebin` for data in the sibling `onefiles` folder.
    File {
        reference: String,
        extension: String,
    },
}

/// One object of an object space: its identity, its type and its data.
#[derive(Clone, Debug)]
pub struct Object {
    pub oid: ExtendedGuid,
    /// [MS-ONESTORE] 2.6.14. The low 16 bits say what kind of object it is ([MS-ONE] 2.1.13).
    pub jcid: u32,
    pub data: ObjectData,
}

impl Object {
    pub fn kind(&self) -> u32 {
        self.jcid & 0xFFFF
    }

    pub fn props(&self) -> Option<&PropertySet> {
        match &self.data {
            ObjectData::Props(p) => Some(p),
            ObjectData::File { .. } => None,
        }
    }
}

/// A set of objects that is revised as a unit: the section itself, or one page.
#[derive(Clone, Debug, Default)]
pub struct ObjectSpace {
    pub id: ExtendedGuid,
    /// Objects by identity. A later declaration of the same identity replaces an earlier one.
    pub objects: BTreeMap<ExtendedGuid, Object>,
    /// Root objects by role: 1 is the content root, 2 the metadata root, 4 version metadata.
    pub roots: BTreeMap<u32, ExtendedGuid>,
    /// The global identification table that was in scope for this space's objects: the
    /// GUID each compact id's index stands for ([MS-ONESTORE] 2.1.3). Properties reference
    /// other objects by compact id, so this is how those references are followed.
    pub ids: BTreeMap<u32, Guid>,
    /// True when the object space is password protected, so its property sets are unreadable.
    pub encrypted: bool,
    /// Objects whose property sets could not be read (a cut-short or damaged file) and were
    /// left out, so the rest of the space can still be used.
    pub damaged: usize,
    /// The index this space gave each GUID in `ids`, so a reference read under one group's
    /// table can be rewritten to an index that means the same thing everywhere in the space.
    canon: BTreeMap<Guid, u32>,
    /// Whole identities by index, for a file in the OneDrive packaging, where a reference
    /// names its object exactly rather than through a GUID table ([`crate::packaged`]).
    exact: BTreeMap<u32, ExtendedGuid>,
    exact_of: BTreeMap<ExtendedGuid, u32>,
}

/// Indexes for exact identities start above any a desktop file can use (24 bits).
const EXACT_BASE: u32 = 0x0100_0000;

impl ObjectSpace {
    /// The index of a compact id that names `identity` exactly, allocated on first use.
    pub(crate) fn exact_index(&mut self, identity: ExtendedGuid) -> u32 {
        if let Some(i) = self.exact_of.get(&identity) {
            return *i;
        }
        let index = EXACT_BASE + self.exact.len() as u32;
        self.exact.insert(index, identity);
        self.exact_of.insert(identity, index);
        index
    }

    /// The space-wide index for a GUID, allocated on first use.
    fn canonical_index(&mut self, guid: Guid) -> u32 {
        if let Some(i) = self.canon.get(&guid) {
            return *i;
        }
        let index = self.canon.len() as u32 + 1;
        self.canon.insert(guid, index);
        self.ids.insert(index, guid);
        index
    }

    /// Rewrites every reference in a property set from the group's table to the space's.
    /// Each group reuses small indexes for different GUIDs, so one merged table would
    /// send a reference to the wrong object. A reference the table cannot resolve is left
    /// as it is and simply finds nothing.
    fn rebase(&mut self, set: &mut PropertySet, table: &GlobalIds) {
        for property in &mut set.properties {
            match &mut property.value {
                Value::ObjectIds(v) | Value::ObjectSpaceIds(v) | Value::ContextIds(v) => {
                    for id in v.iter_mut() {
                        if id.is_zero() {
                            continue;
                        }
                        if let Some(guid) = table.by_index.get(&id.index).copied() {
                            id.index = self.canonical_index(guid);
                        } else {
                            id.index = u32::MAX;
                        }
                    }
                }
                Value::Sets(sets) => {
                    for inner in sets {
                        self.rebase(inner, table);
                    }
                }
                _ => {}
            }
        }
    }
}

impl ObjectSpace {
    pub fn root(&self, role: u32) -> Option<&Object> {
        self.objects.get(self.roots.get(&role)?)
    }

    /// The identity a compact id stands for in this space.
    pub fn identity(&self, id: CompactId) -> Option<ExtendedGuid> {
        if id.is_zero() {
            return None;
        }
        if let Some(exact) = self.exact.get(&id.index) {
            return Some(*exact);
        }
        Some(ExtendedGuid { guid: *self.ids.get(&id.index)?, n: u32::from(id.n) })
    }

    /// An object of this space, by the compact id a property carries.
    pub fn object(&self, id: CompactId) -> Option<&Object> {
        self.objects.get(&self.identity(id)?)
    }

    pub fn content_root(&self) -> Option<&Object> {
        self.root(1)
    }

    pub fn metadata_root(&self) -> Option<&Object> {
        self.root(2)
    }
}

/// A whole `.one` file, read.
#[derive(Clone, Debug)]
pub struct Store {
    pub header: Header,
    /// The root object space first, then the rest in file order.
    pub spaces: Vec<ObjectSpace>,
    pub root_space: ExtendedGuid,
    /// Inserted files (pictures, attachments) by their identity, as byte ranges of the file.
    pub file_data: BTreeMap<Guid, (u64, u64)>,
}

impl Store {
    pub fn space(&self, id: ExtendedGuid) -> Option<&ObjectSpace> {
        self.spaces.iter().find(|s| s.id == id)
    }

    /// The bytes of an inserted file, by the `<ifndf>{GUID}` reference an object carries.
    pub fn file_bytes<'a>(&self, data: &'a [u8], reference: &str) -> Option<&'a [u8]> {
        let guid = parse_ifndf(reference)?;
        let (stp, cb) = *self.file_data.get(&guid)?;
        slice(data, stp, cb, "an inserted file").ok()
    }
}

/// `<ifndf>{B0F45...}` to the GUID it names. Returns `None` for `<file>` and `<invfdo>`.
fn parse_ifndf(reference: &str) -> Option<Guid> {
    let inner = reference.strip_prefix("<ifndf>")?.trim();
    let hex: Vec<u8> = inner.trim_start_matches('{').trim_end_matches('}').bytes().filter(u8::is_ascii_hexdigit).collect();
    if hex.len() != 32 {
        return None;
    }
    let mut n = [0u8; 16];
    for (i, pair) in hex.as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(pair).ok()?;
        n[i] = u8::from_str_radix(s, 16).ok()?;
    }
    // Canonical text order to the file's byte order: the first three fields are little-endian.
    Some(Guid([n[3], n[2], n[1], n[0], n[5], n[4], n[7], n[6], n[8], n[9], n[10], n[11], n[12], n[13], n[14], n[15]]))
}

/// Reads the header and checks that this is a `.one` section file.
pub fn read_header(data: &[u8]) -> Result<Header> {
    read_header_inner(data, false)
}

fn read_header_inner(data: &[u8], allow_toc: bool) -> Result<Header> {
    if (data.len() as u64) < HEADER_SIZE {
        let message = format!("the file is only {} bytes", data.len());
        return Err(if allow_toc { OneError::NotAToc(message) } else { OneError::NotASection(message) });
    }
    let mut r = Reader::new(data, "the header");
    let file_type = Guid(r.guid()?);
    let file = Guid(r.guid()?);
    let _legacy = r.guid()?;
    let format = Guid(r.guid()?);
    if file_type == FILE_TYPE_TOC && !allow_toc {
        return Err(OneError::NotesetFile);
    }
    if file_type != FILE_TYPE_ONE && !(allow_toc && file_type == FILE_TYPE_TOC) {
        let message = format!("the file starts with {file_type}");
        return Err(if allow_toc { OneError::NotAToc(message) } else { OneError::NotASection(message) });
    }
    if format == crate::guid::FILE_FORMAT_PACKAGED {
        return Err(OneError::Packaged);
    }
    if format != FILE_FORMAT {
        let message = format!("unknown format {format}");
        return Err(if allow_toc { OneError::NotAToc(message) } else { OneError::NotASection(message) });
    }
    r.skip(16)?; // four version codes
    r.skip(16)?; // legacy free chunk list and transaction log
    let transactions = r.u32()?;
    r.skip(28)?; // legacy and flag fields
    let ancestor = Guid(r.guid()?);
    r.skip(4)?; // crcName
    let _hashed = chunk_ref64x32(&mut r)?;
    let transaction_log = chunk_ref64x32(&mut r)?;
    let root_list = chunk_ref64x32(&mut r)?;
    let _free = chunk_ref64x32(&mut r)?;
    let expected_length = r.u64()?;
    Ok(Header { file_type, file, ancestor, transactions, expected_length, root_list, transaction_log })
}

fn chunk_ref64x32(r: &mut Reader<'_>) -> Result<ChunkRef> {
    let stp = r.u64()?;
    let cb = u64::from(r.u32()?);
    Ok(ChunkRef { stp, cb })
}

/// Reads a whole `.one` file.
pub fn read(data: &[u8]) -> Result<Store> {
    read_store(data, false)
}

pub(crate) fn read_toc_store(data: &[u8]) -> Result<Store> {
    read_store(data, true)
}

fn read_store(data: &[u8], allow_toc: bool) -> Result<Store> {
    if data.len() as u64 > MAX_FILE {
        return Err(OneError::TooLarge(data.len() as u64));
    }
    // The OneDrive packaging carries the same revision store in another envelope.
    if data.get(48..64) == Some(&crate::guid::FILE_FORMAT_PACKAGED.0[..]) {
        return crate::packaged::read(data, allow_toc).map_err(|e| match e {
            OneError::NotesetFile | OneError::NotAToc(_) | OneError::TooLarge(_) => e,
            other => OneError::PackagedUnreadable(other.to_string()),
        });
    }
    let header = read_header_inner(data, allow_toc)?;
    let mut w = Walk { data, limits: Limits::default(), counts: BTreeMap::new(), file_data: BTreeMap::new() };
    w.counts = transaction_counts(data, header).unwrap_or_default();
    let mut spaces: Vec<ObjectSpace> = Vec::new();
    let mut root_space = ExtendedGuid::ZERO;
    if header.root_list.is_empty(64) {
        return Err(OneError::Corrupt("the file has no root file node list".into()));
    }
    for node in w.list(header.root_list)? {
        match node.id {
            0x004 => root_space = extended_guid(&node.data, 0)?,
            0x008 => {
                let gosid = extended_guid(&node.data, node.ref_len)?;
                let mut space = ObjectSpace { id: gosid, ..ObjectSpace::default() };
                w.object_space(node.chunk, &mut space)?;
                spaces.push(space);
            }
            0x090 => w.file_data_list(node.chunk)?,
            _ => {}
        }
    }
    if let Some(i) = spaces.iter().position(|s| s.id == root_space) {
        spaces.swap(0, i);
    }
    Ok(Store { header, spaces, root_space, file_data: w.file_data })
}

/// How many nodes of each list the last committed transaction left valid.
/// [MS-ONESTORE] 2.3.3. Anything past that is an unfinished write and is ignored.
fn transaction_counts(data: &[u8], header: Header) -> Option<BTreeMap<u32, u32>> {
    if header.transaction_log.is_empty(64) {
        return None;
    }
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut at = header.transaction_log;
    let mut committed = 0u32;
    for _ in 0..MAX_FRAGMENTS {
        let fragment = slice(data, at.stp, at.cb, "the transaction log").ok()?;
        let mut r = Reader::new(fragment, "a transaction log fragment");
        while r.remaining() >= 8 && committed < header.transactions {
            let src = r.u32().ok()?;
            let value = r.u32().ok()?;
            if src == 1 {
                committed += 1; // a sentinel entry ends one transaction
            } else {
                counts.insert(src, value);
            }
        }
        if committed >= header.transactions || fragment.len() < 12 {
            break;
        }
        let mut tail = Reader::new(fragment.get(fragment.len() - 12..)?, "the next log fragment");
        let next = ChunkRef { stp: tail.u64().ok()?, cb: u64::from(tail.u32().ok()?) };
        if next.is_empty(64) || next == at {
            break;
        }
        at = next;
    }
    Some(counts)
}

/// One file node, flattened: its type, the bytes after any chunk reference, and that reference.
struct Node {
    id: u16,
    /// The node's own data, starting at the chunk reference if it has one.
    data: Vec<u8>,
    /// Bytes of the chunk reference at the start of `data` (0 when the node has none).
    ref_len: usize,
    chunk: ChunkRef,
}

#[derive(Debug)]
struct Limits {
    fragments: usize,
    objects: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { fragments: MAX_FRAGMENTS, objects: MAX_OBJECTS }
    }
}

struct Walk<'a> {
    data: &'a [u8],
    limits: Limits,
    counts: BTreeMap<u32, u32>,
    file_data: BTreeMap<Guid, (u64, u64)>,
}

impl Walk<'_> {
    /// Every file node of one list, following its fragments.
    fn list(&mut self, start: ChunkRef) -> Result<Vec<Node>> {
        let mut out = Vec::new();
        let mut at = start;
        let mut seen = Vec::new();
        let mut list_id = None;
        let mut allowed = u32::MAX;
        loop {
            if self.limits.fragments == 0 {
                return Err(OneError::Corrupt("too many file node list fragments".into()));
            }
            self.limits.fragments -= 1;
            if seen.contains(&at.stp) {
                return Err(OneError::Corrupt("a file node list points back at itself".into()));
            }
            seen.push(at.stp);
            let fragment = slice(self.data, at.stp, at.cb, "a file node list")?;
            if fragment.len() < 36 {
                return Err(OneError::Truncated("a file node list fragment"));
            }
            let mut r = Reader::new(fragment, "a file node list header");
            if r.u64()? != LIST_MAGIC {
                return Err(OneError::Corrupt(format!("no file node list at offset {}", at.stp)));
            }
            let id = r.u32()?;
            let _sequence = r.u32()?;
            if *list_id.get_or_insert(id) != id {
                return Err(OneError::Corrupt("a file node list changes identity between fragments".into()));
            }
            if let Some(&n) = self.counts.get(&id) {
                allowed = n;
            }
            let body_end = fragment.len() - 20;
            let mut tail = Reader::new(fragment.get(body_end..).unwrap_or(&[]), "a file node list footer");
            let next = ChunkRef { stp: tail.u64()?, cb: u64::from(tail.u32()?) };
            if tail.u64()? != LIST_FOOTER {
                return Err(OneError::Corrupt(format!("the file node list at {} has no footer", at.stp)));
            }
            let mut terminated = false;
            while r.pos() + 4 <= body_end && (out.len() as u32) < allowed {
                let start = r.pos();
                let word = r.u32()?;
                let id = (word & 0x3FF) as u16;
                let size = ((word >> 10) & 0x1FFF) as usize;
                if id == 0x0FF || (id == 0 && size == 0) {
                    terminated = true;
                    break;
                }
                if size < 4 || start + size > body_end {
                    // Fragments are padded to a multiple of 8 bytes, and in lists the
                    // transaction log does not cover the padding is not always zero (seen in
                    // real desktop backups). Fewer than 8 bytes left over is padding, not a node.
                    if body_end - start < 8 {
                        break;
                    }
                    return Err(OneError::Corrupt(format!("a file node of {size} bytes does not fit its fragment")));
                }
                let base = (word >> 27) & 0xF;
                let body = fragment.get(start + 4..start + size).unwrap_or(&[]);
                let (chunk, ref_len) = if base == 1 || base == 2 {
                    let stp_format = ((word >> 23) & 0x3) as usize;
                    let cb_format = ((word >> 25) & 0x3) as usize;
                    read_chunk_ref(body, stp_format, cb_format)?
                } else {
                    (ChunkRef { stp: 0, cb: 0 }, 0)
                };
                out.push(Node { id, data: body.to_vec(), ref_len, chunk });
                r.skip(size - 4)?;
            }
            // A fragment that ran out of room ends without a terminator node, and its footer
            // still names the next fragment; only a nil next pointer ends the list.
            let _ = terminated;
            if next.is_empty(64) || (out.len() as u32) >= allowed {
                return Ok(out);
            }
            at = next;
        }
    }

    /// An object space manifest list: find its revision manifest list and read the last one.
    fn object_space(&mut self, at: ChunkRef, space: &mut ObjectSpace) -> Result<()> {
        let mut revisions = None;
        for node in self.list(at)? {
            match node.id {
                0x00C => {}                            // the start node repeats the identity
                0x010 => revisions = Some(node.chunk), // all but the last are ignored
                _ => {}
            }
        }
        let Some(list) = revisions else { return Ok(()) };
        self.revisions(list, space)
    }

    /// An object-space reference selects role 1 in the default context ([MS-ONESTORE]
    /// 2.1.5). A later declaration can assign that pair to a revision whose original
    /// role was different. Other contexts can redefine the same objects for page history.
    fn revisions(&mut self, at: ChunkRef, space: &mut ObjectSpace) -> Result<()> {
        let nodes = self.list(at)?;
        let mut starts = BTreeMap::new();
        let mut current = ExtendedGuid::ZERO;
        for (index, node) in nodes.iter().enumerate() {
            let (role_offset, context_offset) = match node.id {
                0x01E => (40, None),
                0x01F => (40, Some(46)),
                0x05C => (20, None),
                0x05D => (20, Some(24)),
                _ => continue,
            };
            let id = extended_guid(&node.data, 0)?;
            if role_offset == 40 {
                starts.insert(id, index);
            }
            let mut role = Reader::new(&node.data, "a revision role");
            role.skip(role_offset)?;
            if role.u32()? == 1
                && context_offset.map(|offset| extended_guid(&node.data, offset)).transpose()?.unwrap_or(ExtendedGuid::ZERO) == ExtendedGuid::ZERO
            {
                current = id;
            }
        }

        // Replay the selected revision's dependencies from oldest to newest so the current
        // objects and roots replace inherited declarations. Dependencies must point backwards.
        let mut chain = Vec::new();
        while current != ExtendedGuid::ZERO {
            let Some(start) = starts.remove(&current) else {
                space.damaged += 1;
                break;
            };
            if chain.last().is_some_and(|selected| start >= *selected) {
                space.damaged += 1;
                break;
            }
            chain.push(start);
            current = extended_guid(&nodes[start].data, 20)?;
        }
        for start in chain.into_iter().rev() {
            let encrypted = nodes[start].data.get(44..46).is_some_and(|flag| flag != [0, 0]);
            let body = nodes.iter().skip(start + 1).take_while(|node| !matches!(node.id, 0x01C | 0x01E | 0x01F));
            self.apply_revision(body, encrypted, space)?;
        }
        Ok(())
    }

    fn apply_revision<'a>(&mut self, nodes: impl Iterator<Item = &'a Node>, encrypted: bool, space: &mut ObjectSpace) -> Result<()> {
        let mut table = GlobalIds::default();
        space.encrypted |= encrypted;
        for node in nodes {
            match node.id {
                0x07C => space.encrypted = true,
                0x022 => table = GlobalIds::default(),
                0x024 => table.add(&node.data)?,
                0x0B0 => self.object_group(node.chunk, &mut table, space)?,
                0x05A => {
                    let oid = extended_guid(&node.data, 0)?;
                    let mut role = Reader::new(&node.data, "a root role");
                    role.skip(20)?;
                    space.roots.insert(role.u32()?, oid);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// An object group: the objects themselves.
    fn object_group(&mut self, at: ChunkRef, table: &mut GlobalIds, space: &mut ObjectSpace) -> Result<()> {
        let mut group_table = table.clone();
        for node in self.list(at)? {
            match node.id {
                0x0B4 | 0x0B8 => {} // group start and end
                0x022 => group_table = GlobalIds::default(),
                0x024 => group_table.add(&node.data)?,
                // A property set object: chunk reference, then oid, jcid, flags, reference count.
                0x0A4 | 0x0A5 | 0x0C4 | 0x0C5 => {
                    let mut r = Reader::new(&node.data, "an object declaration");
                    r.skip(node.ref_len)?;
                    // A declaration naming an id the group's table does not hold costs
                    // that object, not the file, as an unreadable property set does.
                    let Ok(oid) = group_table.resolve(CompactId::from_u32(r.u32()?)) else {
                        space.damaged += 1;
                        continue;
                    };
                    let jcid = r.u32()?;
                    let data = if space.encrypted {
                        ObjectData::Props(PropertySet::default())
                    } else {
                        // A property set that cannot be read costs that object, not the file.
                        let read = slice(self.data, node.chunk.stp, node.chunk.cb, "an object's property set").and_then(parse_object_prop_set);
                        let Ok(mut props) = read else {
                            space.damaged += 1;
                            continue;
                        };
                        space.rebase(&mut props, &group_table);
                        ObjectData::Props(props)
                    };
                    self.insert(space, Object { oid, jcid, data })?;
                }
                // An inserted file: no chunk reference, the data is named by a string.
                0x072 | 0x073 => {
                    let mut r = Reader::new(&node.data, "a file data declaration");
                    let Ok(oid) = group_table.resolve(CompactId::from_u32(r.u32()?)) else {
                        space.damaged += 1;
                        continue;
                    };
                    let jcid = r.u32()?;
                    r.skip(if node.id == 0x072 { 1 } else { 4 })?; // reference count
                    let reference = string_in_storage(&mut r)?;
                    let extension = string_in_storage(&mut r).unwrap_or_default();
                    self.insert(space, Object { oid, jcid, data: ObjectData::File { reference, extension } })?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn insert(&mut self, space: &mut ObjectSpace, object: Object) -> Result<()> {
        if self.limits.objects == 0 {
            return Err(OneError::Corrupt("too many objects".into()));
        }
        self.limits.objects -= 1;
        space.objects.insert(object.oid, object);
        Ok(())
    }

    /// The file data store: the bytes of every inserted file kept inside this file.
    fn file_data_list(&mut self, at: ChunkRef) -> Result<()> {
        for node in self.list(at)? {
            if node.id != 0x094 {
                continue;
            }
            let guid = Guid(node.data.get(node.ref_len..node.ref_len + 16).and_then(|b| <[u8; 16]>::try_from(b).ok()).unwrap_or([0; 16]));
            let object = slice(self.data, node.chunk.stp, node.chunk.cb, "an inserted file")?;
            let mut r = Reader::new(object, "an inserted file");
            if Guid(r.guid()?) != FILE_DATA_HEADER {
                return Err(OneError::Corrupt("an inserted file has the wrong header".into()));
            }
            let length = r.u64()?;
            r.skip(12)?; // unused and reserved
            let start = node.chunk.stp + 36;
            if slice(self.data, start, length, "an inserted file")?.len() as u64 != length {
                return Err(OneError::Truncated("an inserted file"));
            }
            // The whole structure is padded to a multiple of 8 bytes, counted from where it
            // starts (which need not be aligned in the file: real files start it at odd
            // offsets), and the footer follows the padding. [MS-ONESTORE] 2.6.13. Checked
            // against real desktop backups: the footer is at `stp + roundup(36 + length, 8)`.
            let footer_at = file_data_footer_at(node.chunk.stp, length);
            let footer = slice(self.data, footer_at, 16, "the end of an inserted file")?;
            if Guid(<[u8; 16]>::try_from(footer).unwrap_or([0; 16])) != FILE_DATA_FOOTER {
                return Err(OneError::Corrupt("an inserted file has the wrong footer".into()));
            }
            self.file_data.insert(guid, (start, length));
        }
        Ok(())
    }
}

/// Where the footer of an inserted file starts: the structure is padded to a multiple of 8
/// bytes counted from its own start, which is not always an aligned offset in the file.
fn file_data_footer_at(stp: u64, length: u64) -> u64 {
    stp + (36 + length).next_multiple_of(8)
}

/// The table that turns a 4-byte compact id into a full identity. [MS-ONESTORE] 2.1.3.
#[derive(Clone, Default)]
struct GlobalIds {
    by_index: BTreeMap<u32, Guid>,
}

impl GlobalIds {
    fn add(&mut self, data: &[u8]) -> Result<()> {
        let mut r = Reader::new(data, "a global id table entry");
        let index = r.u32()?;
        self.by_index.insert(index, Guid(r.guid()?));
        Ok(())
    }

    fn resolve(&self, id: CompactId) -> Result<ExtendedGuid> {
        if id.is_zero() {
            return Ok(ExtendedGuid::ZERO);
        }
        let guid = *self.by_index.get(&id.index).ok_or_else(|| OneError::Corrupt(format!("no global id {} in the table", id.index)))?;
        Ok(ExtendedGuid { guid, n: u32::from(id.n) })
    }
}

fn extended_guid(data: &[u8], at: usize) -> Result<ExtendedGuid> {
    let mut r = Reader::new(data.get(at..).ok_or(OneError::Truncated("an identity"))?, "an identity");
    Ok(ExtendedGuid { guid: Guid(r.guid()?), n: r.u32()? })
}

/// A chunk reference whose field widths the node header chose. [MS-ONESTORE] 2.4.3.
fn read_chunk_ref(body: &[u8], stp_format: usize, cb_format: usize) -> Result<(ChunkRef, usize)> {
    let (stp_len, stp_shift) = match stp_format {
        0 => (8, 1),
        1 => (4, 1),
        2 => (2, 8),
        _ => (4, 8),
    };
    let (cb_len, cb_shift) = match cb_format {
        0 => (4, 1),
        1 => (8, 1),
        2 => (1, 8),
        _ => (2, 8),
    };
    let mut r = Reader::new(body, "a chunk reference");
    let stp = r.uint(stp_len)?;
    let cb = r.uint(cb_len)?;
    // A "nil" pointer is all bits set, and must stay that way rather than being multiplied.
    let all_set = stp == if stp_len >= 8 { u64::MAX } else { (1u64 << (stp_len * 8)) - 1 };
    let stp = if all_set { u64::MAX } else { stp.saturating_mul(stp_shift) };
    Ok((ChunkRef { stp, cb: cb.saturating_mul(cb_shift) }, stp_len + cb_len))
}

/// A counted UTF-16 string. [MS-ONESTORE] 2.2.3: the count is characters, not bytes.
fn string_in_storage(r: &mut Reader<'_>) -> Result<String> {
    let cch = r.u32()? as usize;
    let bytes = cch.checked_mul(2).ok_or(OneError::Truncated("a string"))?;
    Ok(crate::bytes::utf16(r.take(bytes)?))
}

#[cfg(any(test, feature = "testing"))]
#[allow(dead_code)]
pub mod build {
    //! A builder for synthetic `.one` files, so the tests do not need a real notebook (the
    //! owner's files hold personal data and stay off the repository).

    use super::*;
    use crate::props::tests_support::Build;

    fn onestore_crc32(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        !crc
    }

    /// The JCID flag that says an object holds a property set ([MS-ONESTORE] 2.6.14).
    pub const JCID_PROP_SET: u32 = 0x0002_0000; // IsPropertySet

    #[derive(Default)]
    pub struct One {
        pub data: Vec<u8>,
        next_list: u32,
        counts: Vec<(u32, u32)>,
        file_type: Guid,
        file_identity: Guid,
    }

    pub struct Decl {
        pub oid: u32,
        pub jcid: u32,
        pub props: Vec<u8>,
    }

    /// An inserted-file object referenced by a picture or attachment in a synthetic section.
    pub struct FileDecl {
        pub oid: u32,
        pub reference: String,
        pub extension: String,
        /// The container's type: a picture container or an embedded file container.
        pub jcid: u32,
    }

    impl One {
        pub fn new() -> One {
            One {
                data: vec![0; HEADER_SIZE as usize],
                next_list: 0x10,
                counts: Vec::new(),
                file_type: FILE_TYPE_ONE,
                file_identity: Self::guid(0x77),
            }
        }

        fn put(&mut self, bytes: &[u8]) -> ChunkRef {
            while !self.data.len().is_multiple_of(8) {
                self.data.push(0);
            }
            let stp = self.data.len() as u64;
            self.data.extend_from_slice(bytes);
            ChunkRef { stp, cb: bytes.len() as u64 }
        }

        /// A file node with a chunk reference (8-byte pointer, 4-byte size) and extra data.
        fn node(id: u16, base: u32, chunk: Option<ChunkRef>, rest: &[u8]) -> Vec<u8> {
            let mut body = Vec::new();
            if let Some(c) = chunk {
                body.extend_from_slice(&c.stp.to_le_bytes());
                body.extend_from_slice(&(c.cb as u32).to_le_bytes());
            }
            body.extend_from_slice(rest);
            let size = 4 + body.len();
            let word = u32::from(id) | ((size as u32) << 10) | (base << 27) | (1 << 31);
            let mut out = word.to_le_bytes().to_vec();
            out.extend_from_slice(&body);
            out
        }

        /// Wraps file nodes in a fragment and writes it.
        fn fragment(&mut self, nodes: Vec<Vec<u8>>) -> ChunkRef {
            let id = self.next_list;
            self.next_list += 1;
            self.counts.push((id, nodes.len() as u32));
            let mut body = Vec::new();
            body.extend_from_slice(&LIST_MAGIC.to_le_bytes());
            body.extend_from_slice(&id.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());
            for n in nodes {
                body.extend_from_slice(&n);
            }
            body.extend_from_slice(&u64::MAX.to_le_bytes()); // nextFragment: nil
            body.extend_from_slice(&0u32.to_le_bytes());
            body.extend_from_slice(&LIST_FOOTER.to_le_bytes());
            self.put(&body)
        }

        /// A made-up identity for compact index `n`. All four bytes of the index are kept, so
        /// identities past 255 stay apart: a page of many lines and drawings numbers past it.
        pub fn guid(n: u32) -> Guid {
            let mut g = [0u8; 16];
            g[..4].copy_from_slice(&n.to_le_bytes());
            g[15] = 0xAA;
            Guid(g)
        }

        /// RevisionManifestListStartFND body: the extended GUID, then nInstance (MS-ONESTORE 2.4.x).
        fn revision_list_start(n: u8) -> Vec<u8> {
            let mut out = Self::egid(n);
            out.extend_from_slice(&0u32.to_le_bytes());
            out
        }

        /// The fields an outline element must carry: its times, child level and authors.
        fn element_common(element: &mut Build, author: u32) {
            element.u32(0x1400_1D7A, 0x5F00_0000); // LastModifiedTime
            element.u32(0x1400_1D09, 0x5F00_0000); // CreationTimeStamp
            element.u8(0x0C00_1C03, 0); // OutlineElementChildLevel
            element.object(0x2000_1D78, author); // AuthorOriginal
            element.object(0x2000_1D79, author); // AuthorMostRecent
        }

        fn egid(n: u8) -> Vec<u8> {
            let mut out = Self::guid(u32::from(n)).0.to_vec();
            out.extend_from_slice(&1u32.to_le_bytes());
            out
        }

        /// An object group holding the given declarations, all under one global id table.
        fn group(&mut self, decls: &[Decl]) -> ChunkRef {
            self.group_with_ids(decls, &[])
        }

        /// The same, with extra entries in the global id table: the identities of other
        /// object spaces, which a property references by compact id.
        fn group_with_ids(&mut self, decls: &[Decl], extra: &[u32]) -> ChunkRef {
            self.group_with_files(decls, &[], extra)
        }

        fn group_with_files(&mut self, decls: &[Decl], files: &[FileDecl], extra: &[u32]) -> ChunkRef {
            self.group_omitting(decls, files, extra, None)
        }

        fn group_omitting(&mut self, decls: &[Decl], files: &[FileDecl], extra: &[u32], omit: Option<u32>) -> ChunkRef {
            let mut nodes = vec![One::node(0x0B4, 0, None, &Self::egid(9)), One::node(0x022, 0, None, &[])];
            let mut indexes: Vec<u32> =
                decls.iter().map(|d| d.oid >> 8).chain(files.iter().map(|f| f.oid >> 8)).chain(extra.iter().copied()).collect();
            indexes.sort_unstable();
            indexes.dedup();
            indexes.retain(|i| Some(*i) != omit);
            for i in &indexes {
                let mut e = i.to_le_bytes().to_vec();
                e.extend_from_slice(&Self::guid(*i).0);
                nodes.push(One::node(0x024, 0, None, &e));
            }
            nodes.push(One::node(0x028, 0, None, &[]));
            for d in decls {
                let blob = self.put(&d.props);
                let mut rest = d.oid.to_le_bytes().to_vec();
                rest.extend_from_slice(&d.jcid.to_le_bytes());
                rest.push(0); // flags
                rest.push(1); // reference count
                nodes.push(One::node(0x0A4, 1, Some(blob), &rest));
            }
            for file in files {
                let mut rest = file.oid.to_le_bytes().to_vec();
                rest.extend_from_slice(&file.jcid.to_le_bytes()); // the container's type
                rest.push(1); // reference count
                rest.extend_from_slice(&stored_string(&file.reference));
                rest.extend_from_slice(&stored_string(&file.extension));
                nodes.push(One::node(0x072, 0, None, &rest));
            }
            nodes.push(One::node(0x0B8, 0, None, &[]));
            self.fragment(nodes)
        }

        /// One object space: its objects and the root object of role 1.
        pub fn space(&mut self, gosid: u8, decls: &[Decl], root_oid: u32) -> ChunkRef {
            self.space_with(gosid, decls, root_oid, false)
        }

        /// One object space whose group table leaves out `omit`, so a declaration
        /// naming that index cannot be resolved: a damaged section, in miniature.
        pub fn space_omitting_table_entry(&mut self, gosid: u8, decls: &[Decl], root_oid: u32, omit: u32) -> ChunkRef {
            let group = self.group_omitting(decls, &[], &[], Some(omit));
            self.space_from_group(gosid, group, &[(root_oid, 1)], false)
        }

        /// An object space with content and metadata roots.
        pub fn space_with_metadata(&mut self, gosid: u8, decls: &[Decl], root_oid: u32, metadata_oid: u32, extra_ids: &[u32]) -> ChunkRef {
            let group = self.group_with_ids(decls, extra_ids);
            self.space_from_group(gosid, group, &[(root_oid, 1), (metadata_oid, 2)], false)
        }

        /// One object space whose objects reference other object spaces by compact id.
        pub fn space_ids(&mut self, gosid: u8, decls: &[Decl], root_oid: u32, extra_ids: &[u32]) -> ChunkRef {
            let group = self.group_with_ids(decls, extra_ids);
            self.space_from_group(gosid, group, &[(root_oid, 1)], false)
        }

        /// An object space with synthetic inserted files referenced by its properties.
        pub fn space_with_files(&mut self, gosid: u8, decls: &[Decl], files: &[FileDecl], root_oid: u32, extra_ids: &[u32]) -> ChunkRef {
            let group = self.group_with_files(decls, files, extra_ids);
            self.space_from_group(gosid, group, &[(root_oid, 1)], false)
        }

        /// The same, with the revision manifest's encryption flag set: a protected section.
        pub fn space_with(&mut self, gosid: u8, decls: &[Decl], root_oid: u32, encrypted: bool) -> ChunkRef {
            let group = self.group(decls);
            self.space_from_group(gosid, group, &[(root_oid, 1)], encrypted)
        }

        fn space_from_group(&mut self, gosid: u8, group: ChunkRef, roots: &[(u32, u32)], encrypted: bool) -> ChunkRef {
            let mut manifest = Vec::new();
            manifest.extend_from_slice(&Self::egid(gosid)); // rid
            manifest.extend_from_slice(&[0; 20]); // no dependency
            manifest.extend_from_slice(&1u32.to_le_bytes()); // role 1
            manifest.extend_from_slice(&if encrypted { 2u16 } else { 0 }.to_le_bytes());
            let mut revision_nodes = vec![One::node(0x014, 0, None, &Self::revision_list_start(gosid)), One::node(0x01E, 0, None, &manifest)];
            revision_nodes.push(One::node(0x0B0, 2, Some(group), &Self::egid(9)));
            for (root_oid, role) in roots {
                let mut root = Self::guid(root_oid >> 8).0.to_vec();
                root.extend_from_slice(&(root_oid & 0xFF).to_le_bytes());
                root.extend_from_slice(&role.to_le_bytes());
                revision_nodes.push(One::node(0x05A, 0, None, &root));
            }
            revision_nodes.push(One::node(0x01C, 0, None, &[]));
            self.space_from_revisions(gosid, revision_nodes)
        }

        fn space_from_revisions(&mut self, gosid: u8, nodes: Vec<Vec<u8>>) -> ChunkRef {
            let revisions = self.fragment(nodes);
            let space_nodes = vec![One::node(0x00C, 0, None, &Self::egid(gosid)), One::node(0x010, 2, Some(revisions), &[])];
            self.fragment(space_nodes)
        }

        /// A page whose current revision inherits its content and removes the first outline
        /// element. The last revision in the file is a snapshot from before the removal.
        fn page_with_history(&mut self, gosid: u8, base: ChunkRef, root_oid: u32, metadata_oid: u32, outline_oid: u32, elements: &[u32]) -> ChunkRef {
            let start = |id, dependency: Option<u8>, role: u32, context: Option<u8>| {
                let mut data = Self::egid(id);
                data.extend(dependency.map_or_else(|| vec![0; 20], Self::egid));
                data.extend(role.to_le_bytes());
                data.extend([0; 2]);
                if let Some(context) = context {
                    data.extend(Self::egid(context));
                }
                Self::node(if context.is_some() { 0x01F } else { 0x01E }, 0, None, &data)
            };
            let root = |oid: u32, role: u32| {
                let mut data = Self::guid(oid >> 8).0.to_vec();
                data.extend((oid & 0xFF).to_le_bytes());
                data.extend(role.to_le_bytes());
                Self::node(0x05A, 0, None, &data)
            };

            let (removed, kept) = elements.split_at(elements.len().min(1));
            let mut outline_group = |children: &[u32]| {
                let mut outline = Build::default();
                outline.objects(P_ELEMENT_CHILDREN, children);
                outline.u32(0x1400_1D7A, 0x5F00_0000); // LastModifiedTime
                outline.u8(0x0C00_1C03, 0); // OutlineElementChildLevel
                outline.data(0x1C00_1C12, &[1, 0, 0, 0, 0, 0, 0, 0]); // RgOutlineIndentDistance
                let indexes: Vec<_> = children.iter().map(|oid| oid >> 8).collect();
                self.group_with_ids(&[Decl { oid: outline_oid, jcid: JCID_PROP_SET | J_OUTLINE, props: outline.finish() }], &indexes)
            };
            let current = outline_group(kept);
            let historical = outline_group(removed);

            let mut label = Self::egid(0x91);
            label.extend(1u32.to_le_bytes());
            self.space_from_revisions(
                gosid,
                vec![
                    Self::node(0x014, 0, None, &Self::revision_list_start(gosid)),
                    start(0x90, None, 1, None),
                    Self::node(0x0B0, 2, Some(base), &Self::egid(9)),
                    root(root_oid, 1),
                    root(metadata_oid, 2),
                    Self::node(0x01C, 0, None, &[]),
                    start(0x91, Some(0x90), 4, None),
                    Self::node(0x0B0, 2, Some(current), &Self::egid(10)),
                    Self::node(0x01C, 0, None, &[]),
                    start(0x92, Some(0x90), 1, Some(0x93)),
                    Self::node(0x0B0, 2, Some(historical), &Self::egid(11)),
                    Self::node(0x01C, 0, None, &[]),
                    Self::node(0x05C, 0, None, &label),
                ],
            )
        }

        /// An inserted file, returning the node that the file data store list needs.
        pub fn file_data(&mut self, guid: Guid, bytes: &[u8]) -> Vec<u8> {
            let mut object = FILE_DATA_HEADER.0.to_vec();
            object.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            object.extend_from_slice(&[0; 12]);
            object.extend_from_slice(bytes);
            while !object.len().is_multiple_of(8) {
                object.push(0);
            }
            object.extend_from_slice(&FILE_DATA_FOOTER.0);
            let chunk = self.put(&object);
            One::node(0x094, 1, Some(chunk), &guid.0)
        }

        /// Writes the root list and the header. `spaces` are `(gosid, list)` pairs.
        pub fn finish(mut self, spaces: &[(u8, ChunkRef)], root: u8, file_data: Vec<Vec<u8>>) -> Vec<u8> {
            let store = if file_data.is_empty() { None } else { Some(self.fragment(file_data)) };
            let mut nodes = Vec::new();
            for (gosid, list) in spaces {
                nodes.push(One::node(0x008, 2, Some(*list), &Self::egid(*gosid)));
            }
            nodes.push(One::node(0x004, 0, None, &Self::egid(root)));
            if let Some(s) = store {
                nodes.push(One::node(0x090, 2, Some(s), &[]));
            }
            let root_list = self.fragment(nodes);
            // The transaction log: one entry per list, then a sentinel.
            let mut log = Vec::new();
            for (id, count) in &self.counts {
                log.extend_from_slice(&id.to_le_bytes());
                log.extend_from_slice(&count.to_le_bytes());
            }
            let checksum = onestore_crc32(&log);
            log.extend_from_slice(&1u32.to_le_bytes());
            log.extend_from_slice(&checksum.to_le_bytes());
            log.extend_from_slice(&[0xFF; 8]); // nextFragment: nil
            log.extend_from_slice(&0u32.to_le_bytes());
            let log_ref = self.put(&log);

            let mut h = Vec::with_capacity(HEADER_SIZE as usize);
            h.extend_from_slice(&self.file_type.0);
            h.extend_from_slice(&self.file_identity.0);
            h.extend_from_slice(&[0; 16]);
            h.extend_from_slice(&FILE_FORMAT.0);
            for _ in 0..4 {
                h.extend_from_slice(&0x2Au32.to_le_bytes());
            }
            h.extend_from_slice(&[0; 16]);
            h.extend_from_slice(&1u32.to_le_bytes()); // cTransactionsInLog
            h.extend_from_slice(&[0; 28]);
            h.extend_from_slice(&[0; 16]); // guidAncestor
            h.extend_from_slice(&0u32.to_le_bytes()); // crcName
            let put_ref = |h: &mut Vec<u8>, c: ChunkRef| {
                h.extend_from_slice(&c.stp.to_le_bytes());
                h.extend_from_slice(&(c.cb as u32).to_le_bytes());
            };
            put_ref(&mut h, ChunkRef { stp: u64::MAX, cb: 0 }); // hashed chunk list
            put_ref(&mut h, log_ref);
            put_ref(&mut h, root_list);
            put_ref(&mut h, ChunkRef { stp: u64::MAX, cb: 0 }); // free chunk list
            let total = self.data.len() as u64;
            h.extend_from_slice(&total.to_le_bytes());
            h.resize(HEADER_SIZE as usize, 0);
            self.data.splice(0..HEADER_SIZE as usize, h);
            self.data
        }
    }

    fn stored_string(value: &str) -> Vec<u8> {
        let units: Vec<u16> = value.encode_utf16().collect();
        let mut out = (units.len() as u32).to_le_bytes().to_vec();
        out.extend(units.into_iter().flat_map(u16::to_le_bytes));
        out
    }

    /// A whole section file with pages on it, built the way OneNote lays one out
    /// ([MS-ONE] 2.1.14, 2.2.17, 2.2.18): a section node listing a page series, the series
    /// pointing at one object space per page with its metadata beside it.
    #[derive(Default)]
    pub struct OneNote {
        pages: Vec<(String, u8, Vec<Line>, Vec<Attachment>)>,
        /// Ink by page index.
        ink: Vec<(usize, Pen, Vec<Vec<(i64, i64, i64)>>)>,
        color: Option<u32>,
        identity: u8,
        page_history: bool,
        stale_section_metadata: bool,
    }

    /// The pen of a synthetic drawing.
    #[derive(Clone, Default)]
    pub struct Pen {
        /// A COLORREF, or none for the automatic colour.
        pub colour: Option<u32>,
        /// Nib width in ink units.
        pub width: f32,
        /// Whether the strokes carry the third value as pressure.
        pub pressure: bool,
        pub highlighter: bool,
        /// Where the drawing sits, in half-inches.
        pub offset: (f32, f32),
        /// Scaling of the drawing; 0 leaves it out.
        pub scale: (f32, f32),
        /// How many of the first strokes have a path cut short.
        pub damaged: usize,
        /// The lower limit of the pressure dimension; its upper limit is 32767.
        pub pressure_floor: i32,
    }

    /// A number as ink paths store it.
    fn signed(out: &mut Vec<u8>, value: i64) {
        unsigned(out, (value.unsigned_abs() << 1) | u64::from(value < 0));
    }

    fn unsigned(out: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            out.push((value & 0x7F) as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    /// The objects of one drawing: a container, its data, the pen and a node per stroke,
    /// numbered from `base` up. The page's own objects must all lie below `base`.
    fn drawing(pen: &Pen, strokes: &[Vec<(i64, i64, i64)>], base: u32, decls: &mut Vec<Decl>) -> u32 {
        let oid = |n: u32| ((base + n) << 8) | 1;
        let (container, data, properties) = (oid(0), oid(1), oid(2));
        let stroke_oids: Vec<u32> = (0..strokes.len() as u32).map(|n| oid(3 + n)).collect();

        let mut node = Build::default();
        node.object(0x2000_3415, data);
        node.u32(0x1400_1C14, pen.offset.0.to_bits());
        node.u32(0x1400_1C15, pen.offset.1.to_bits());
        if pen.scale.0 > 0.0 {
            node.u32(0x1400_1C46, pen.scale.0.to_bits());
            node.u32(0x1400_1C47, pen.scale.1.to_bits());
        }
        decls.push(Decl { oid: container, jcid: 0x0006_0014, props: node.finish() });
        let mut node = Build::default();
        node.objects(0x2400_3416, &stroke_oids);
        decls.push(Decl { oid: data, jcid: JCID_PROP_SET | 0x003B, props: node.finish() });

        // X, Y and, if asked for, normal pressure: GUID, lower, upper, unit, resolution.
        let record = |guid: [u8; 16], lower: i32, upper: i32, unit: u32, resolution: f32| {
            let mut out = guid.to_vec();
            out.extend(lower.to_le_bytes());
            out.extend(upper.to_le_bytes());
            out.extend(unit.to_le_bytes());
            out.extend(resolution.to_le_bytes());
            out
        };
        let x = [0x8F, 0x6A, 0x8A, 0x59, 0xC0, 0x52, 0xA0, 0x4B, 0x93, 0xAF, 0xAF, 0x35, 0x74, 0x11, 0xA5, 0x61];
        let y = [0x75, 0x9F, 0x3F, 0xB5, 0xE0, 0x04, 0x98, 0x44, 0xA7, 0xEE, 0xC3, 0x0D, 0xBB, 0x5A, 0x90, 0x11];
        let force = [0x2D, 0x50, 0x07, 0x73, 0xF4, 0xF9, 0x18, 0x4E, 0xB3, 0xF2, 0x2C, 0xE1, 0xB1, 0xA3, 0x61, 0x0C];
        let mut dimensions = record(x, 0, i32::MAX, 2, 1000.0);
        dimensions.extend(record(y, 0, i32::MAX, 2, 1000.0));
        if pen.pressure {
            dimensions.extend(record(force, pen.pressure_floor, 32767, 0, 0.0));
        }
        let mut node = Build::default();
        node.data(0x1C00_340A, &dimensions);
        if pen.width > 0.0 {
            node.u32(0x1400_340C, pen.width.to_bits());
            node.u32(0x1400_340D, pen.width.to_bits());
        }
        if let Some(colour) = pen.colour {
            node.u32(0x1400_340F, colour);
        }
        if pen.highlighter {
            node.u8(0x0C00_3413, 9);
        }
        decls.push(Decl { oid: properties, jcid: 0x0012_0048, props: node.finish() });

        for (n, (stroke, stroke_oid)) in strokes.iter().zip(&stroke_oids).enumerate() {
            let mut values = Vec::new();
            for dimension in 0..if pen.pressure { 3 } else { 2 } {
                let mut last = 0;
                for point in stroke {
                    let value = [point.0, point.1, point.2][dimension];
                    values.push(value - last);
                    last = value;
                }
            }
            let mut path = Vec::new();
            unsigned(&mut path, (values.len() as u64) << 1);
            for value in values {
                signed(&mut path, value);
            }
            if n < pen.damaged {
                path.pop();
            }
            let mut node = Build::default();
            node.data(0x1C00_340B, &path);
            node.object(0x2000_3409, properties);
            decls.push(Decl { oid: *stroke_oid, jcid: JCID_PROP_SET | 0x0047, props: node.finish() });
        }
        container
    }

    /// Synthetic picture or attached file on a page.
    #[derive(Clone)]
    pub struct Attachment {
        kind: AttachmentKind,
        name: String,
        alt: String,
        extension: String,
        bytes: Option<Vec<u8>>,
        reference: Option<String>,
        /// The size OneNote shows a picture at, in half-inches (PictureWidth, PictureHeight).
        size: Option<(f32, f32)>,
    }

    impl Attachment {
        /// Gives a picture the size OneNote shows it at, in half-inches, as a page scaled
        /// for a high-DPI display stores it.
        pub fn sized(mut self, width: f32, height: f32) -> Attachment {
            self.size = Some((width, height));
            self
        }
    }

    #[derive(Clone)]
    enum AttachmentKind {
        Picture,
        File,
    }

    /// One line of text on a page, with its marks and optional paragraph style.
    #[derive(Clone)]
    pub struct Line {
        pub text: String,
        pub bold: bool,
        pub italic: bool,
        pub underline: bool,
        pub strike: bool,
        pub superscript: bool,
        pub subscript: bool,
        pub font: Option<String>,
        pub font_size: Option<u16>,
        pub color: Option<u32>,
        pub highlight: Option<u32>,
        pub paragraph_style_id: Option<String>,
        pub paragraph_bold: bool,
        pub paragraph_italic: bool,
        pub paragraph_font: Option<String>,
        pub paragraph_font_size: Option<u16>,
        pub paragraph_color: Option<u32>,
    }

    impl Line {
        pub fn with_paragraph_style(mut self, id: &str) -> Line {
            self.paragraph_style_id = Some(id.to_string());
            self
        }

        pub fn with_paragraph_bold(mut self, bold: bool) -> Line {
            self.paragraph_bold = bold;
            self
        }

        pub fn with_paragraph_italic(mut self, italic: bool) -> Line {
            self.paragraph_italic = italic;
            self
        }

        pub fn with_paragraph_font(mut self, font: &str) -> Line {
            self.paragraph_font = Some(font.to_string());
            self
        }

        pub fn with_paragraph_font_size(mut self, half_points: u16) -> Line {
            self.paragraph_font_size = Some(half_points);
            self
        }

        pub fn with_paragraph_color(mut self, colorref: u32) -> Line {
            self.paragraph_color = Some(colorref);
            self
        }

        pub fn with_underline(mut self) -> Line {
            self.underline = true;
            self
        }

        pub fn with_strike(mut self) -> Line {
            self.strike = true;
            self
        }

        pub fn with_superscript(mut self) -> Line {
            self.superscript = true;
            self
        }

        pub fn with_subscript(mut self) -> Line {
            self.subscript = true;
            self
        }

        pub fn with_font(mut self, font: &str) -> Line {
            self.font = Some(font.to_string());
            self
        }

        pub fn with_font_size(mut self, half_points: u16) -> Line {
            self.font_size = Some(half_points);
            self
        }

        pub fn with_color(mut self, colorref: u32) -> Line {
            self.color = Some(colorref);
            self
        }

        pub fn with_highlight(mut self, colorref: u32) -> Line {
            self.highlight = Some(colorref);
            self
        }
    }

    // The property ids and object types the builder writes. The reader has its own copies,
    // so a wrong constant on either side fails a test instead of passing silently.
    const P_ELEMENT_CHILDREN: u32 = 0x2400_1C20;
    const P_CONTENT_CHILDREN: u32 = 0x2400_1C1F;
    const P_CHILD_SPACES: u32 = 0x2C00_1D63;
    const P_META_ABOVE: u32 = 0x2400_3442;
    const P_CACHED_TITLE: u32 = 0x1C00_1CF3;
    const P_PAGE_LEVEL: u32 = 0x1400_1DFF;
    const P_TEXT: u32 = 0x1C00_1C22;
    const P_RUN_FORMATTING: u32 = 0x2400_1E13;
    const P_BOLD: u32 = 0x0800_1C04;
    const P_ITALIC: u32 = 0x0800_1C05;
    const P_UNDERLINE: u32 = 0x0800_1C06;
    const P_STRIKE: u32 = 0x0800_1C07;
    const P_SUPERSCRIPT: u32 = 0x0800_1C08;
    const P_SUBSCRIPT: u32 = 0x0800_1C09;
    const P_FONT: u32 = 0x1C00_1C0A;
    const P_FONT_SIZE: u32 = 0x1000_1C0B;
    const P_FONT_COLOR: u32 = 0x1400_1C0C;
    const P_HIGHLIGHT: u32 = 0x1400_1C0D;
    const P_PARAGRAPH_STYLE: u32 = 0x2000_342C;
    const P_PARAGRAPH_STYLE_ID: u32 = 0x1C00_345A;
    const P_CREATED: u32 = 0x1800_1C65; // TopologyCreationTimeStamp
    const AUTHOR_OID: u32 = 0x0082_0001; // the page author object
    const SYNTHETIC_TIME: u64 = 133_500_000_000_000_000; // a fixed FILETIME, so the files are stable
    const J_SECTION: u32 = 0x0006_0007; // SectionNode
    const J_PAGE_SERIES: u32 = 0x0006_0008; // PageSeriesNode
    const J_PAGE: u32 = 0x0006_000B; // PageNode
    const J_OUTLINE: u32 = 0x0006_000C; // OutlineNode
    const J_OUTLINE_ELEMENT: u32 = 0x0006_000D; // OutlineElementNode
    const J_RICH_TEXT: u32 = 0x0006_000E; // RichTextNode
    const J_PAGE_META: u32 = 0x0002_0030; // PageMetadata
    const J_PAGE_MANIFEST: u32 = 0x0006_0037; // PageManifestNode
    const J_STYLE: u32 = 0x0012_004D; // ParagraphStyleObject

    impl OneNote {
        pub fn new() -> OneNote {
            OneNote { pages: Vec::new(), color: None, identity: 0x77, ..OneNote::default() }
        }

        /// Stores a prior snapshot for each page. The first line is deleted in the current revision.
        pub fn with_page_history(mut self) -> OneNote {
            self.page_history = true;
            self
        }

        /// Writes page-local metadata alongside stale section-level references.
        pub fn with_stale_section_metadata(mut self) -> OneNote {
            self.stale_section_metadata = true;
            self
        }

        /// Gives a synthetic section a notebook-format identity for TOC matching tests.
        pub fn with_identity(mut self, identity: u8) -> OneNote {
            self.identity = identity;
            self
        }

        /// Adds a synthetic section metadata color.
        pub fn with_color(mut self, color: u32) -> OneNote {
            self.color = Some(color);
            self
        }

        pub fn file_identity(identity: u8) -> Guid {
            One::guid(u32::from(identity))
        }

        pub fn line(text: &str) -> Line {
            Line {
                text: text.to_string(),
                bold: false,
                italic: false,
                underline: false,
                strike: false,
                superscript: false,
                subscript: false,
                font: None,
                font_size: None,
                color: None,
                highlight: None,
                paragraph_style_id: None,
                paragraph_bold: false,
                paragraph_italic: false,
                paragraph_font: None,
                paragraph_font_size: None,
                paragraph_color: None,
            }
        }

        pub fn styled(text: &str, bold: bool, italic: bool) -> Line {
            Line { bold, italic, ..Self::line(text) }
        }

        /// Adds a page. `level` is OneNote's page level, 1 for a page and 2 or 3 for a
        /// sub-page of the page above it.
        pub fn page(&mut self, title: &str, level: u8, lines: &[Line]) {
            self.pages.push((title.to_string(), level, lines.to_vec(), Vec::new()));
        }

        /// Adds a page containing synthetic inserted pictures and files.
        pub fn page_with_attachments(&mut self, title: &str, level: u8, lines: &[Line], attachments: &[Attachment]) {
            self.pages.push((title.to_string(), level, lines.to_vec(), attachments.to_vec()));
        }

        /// Adds a page with a drawing on it. Each point is x and y in ink units and a
        /// pressure from 0 to 32767.
        pub fn page_with_ink(&mut self, title: &str, lines: &[Line], pen: Pen, strokes: &[&[(i64, i64, i64)]]) {
            self.ink.push((self.pages.len(), pen, strokes.iter().map(|s| s.to_vec()).collect()));
            self.page(title, 1, lines);
        }

        pub fn picture(name: &str, alt: &str, extension: &str, bytes: &[u8]) -> Attachment {
            Attachment {
                kind: AttachmentKind::Picture,
                name: name.to_string(),
                alt: alt.to_string(),
                extension: extension.to_string(),
                bytes: Some(bytes.to_vec()),
                reference: None,
                size: None,
            }
        }

        /// Adds a picture reference without its file data, for missing-data regression cases.
        pub fn picture_without_data(name: &str, alt: &str, extension: &str) -> Attachment {
            Attachment {
                kind: AttachmentKind::Picture,
                name: name.to_string(),
                alt: alt.to_string(),
                extension: extension.to_string(),
                bytes: None,
                reference: None,
                size: None,
            }
        }

        /// Points a picture at a .onebin file beside its section.
        pub fn external_picture(name: &str, alt: &str, extension: &str, sidecar: &str) -> Attachment {
            let mut picture = Self::picture_without_data(name, alt, extension);
            picture.reference = Some(format!("<file>{sidecar}"));
            picture
        }

        pub fn file(name: &str, extension: &str, bytes: &[u8]) -> Attachment {
            Attachment {
                kind: AttachmentKind::File,
                name: name.to_string(),
                alt: String::new(),
                extension: extension.to_string(),
                bytes: Some(bytes.to_vec()),
                reference: None,
                size: None,
            }
        }

        pub fn with_page(mut self, title: &str, lines: &[Line]) -> OneNote {
            self.page(title, 1, lines);
            self
        }

        /// Writes the file.
        pub fn finish(self) -> Vec<u8> {
            let mut one = One::new();
            one.file_identity = One::guid(u32::from(self.identity));
            let mut spaces = Vec::new();
            // One object space per page: manifest, page, outline, elements and their text.
            let mut file_data = Vec::new();
            let mut next_file = 0u8;
            for (i, (title, level, lines, attachments)) in self.pages.iter().enumerate() {
                let gosid = (10 + i) as u8;
                let mut decls = Vec::new();
                let mut file_decls = Vec::new();
                let (manifest_oid, page_oid, outline_oid) = (0x0000_0101, 0x0000_0201, 0x0000_0301);
                let mut manifest = Build::default();
                manifest.objects(P_CONTENT_CHILDREN, &[page_oid]);
                decls.push(Decl { oid: manifest_oid, jcid: JCID_PROP_SET | J_PAGE_MANIFEST, props: manifest.finish() });
                let mut children = vec![outline_oid];
                // Drawings are numbered after everything else on the page: three objects for
                // each line or attachment from 4 up, then the page's metadata.
                let mut base = (5 + (lines.len() + attachments.len()) * 3) as u32;
                for (_, pen, strokes) in self.ink.iter().filter(|(at, ..)| *at == i) {
                    children.push(drawing(pen, strokes, base, &mut decls));
                    base += 3 + strokes.len() as u32;
                }
                let mut page = Build::default();
                page.objects(P_ELEMENT_CHILDREN, &children);
                decls.push(Decl { oid: page_oid, jcid: JCID_PROP_SET | J_PAGE, props: page.finish() });
                // One outline element per line, each holding one rich text node.
                let element_oids: Vec<u32> = (0..lines.len() + attachments.len()).map(|n| ((4 + n * 3) as u32) << 8 | 1).collect();
                let mut outline = Build::default();
                outline.objects(P_ELEMENT_CHILDREN, &element_oids);
                outline.u32(0x1400_1D7A, 0x5F00_0000); // LastModifiedTime
                outline.u8(0x0C00_1C03, 0); // OutlineElementChildLevel
                outline.data(0x1C00_1C12, &[1, 0, 0, 0, 0, 0, 0, 0]); // RgOutlineIndentDistance: one zero distance
                decls.push(Decl { oid: outline_oid, jcid: JCID_PROP_SET | J_OUTLINE, props: outline.finish() });
                for (n, line) in lines.iter().enumerate() {
                    let element_oid = element_oids.get(n).copied().unwrap_or(0);
                    let text_oid = ((5 + n * 3) as u32) << 8 | 1;
                    let style_oid = ((6 + n * 3) as u32) << 8 | 1;
                    let mut element = Build::default();
                    element.objects(P_CONTENT_CHILDREN, &[text_oid]);
                    One::element_common(&mut element, AUTHOR_OID);
                    decls.push(Decl { oid: element_oid, jcid: JCID_PROP_SET | J_OUTLINE_ELEMENT, props: element.finish() });
                    let mut text = Build::default();
                    text.text(P_TEXT, &line.text);
                    text.u32(0x1400_1D7A, 0x5F00_0000); // LastModifiedTime
                    text.objects(P_RUN_FORMATTING, &[style_oid]);
                    let has_paragraph_style = line.paragraph_style_id.is_some()
                        || line.paragraph_bold
                        || line.paragraph_italic
                        || line.paragraph_font.is_some()
                        || line.paragraph_font_size.is_some()
                        || line.paragraph_color.is_some();
                    if has_paragraph_style {
                        let pstyle_oid = ((0x9000 + n) as u32) << 8 | 1;
                        text.object(P_PARAGRAPH_STYLE, pstyle_oid);
                        let mut pstyle = Build::default();
                        if let Some(style_id) = &line.paragraph_style_id {
                            pstyle.text(P_PARAGRAPH_STYLE_ID, style_id);
                        }
                        if line.paragraph_bold {
                            pstyle.bool(P_BOLD, true);
                        }
                        if line.paragraph_italic {
                            pstyle.bool(P_ITALIC, true);
                        }
                        if let Some(font) = &line.paragraph_font {
                            pstyle.text(P_FONT, font);
                        }
                        if let Some(size) = line.paragraph_font_size {
                            pstyle.u16(P_FONT_SIZE, size);
                        }
                        if let Some(color) = line.paragraph_color {
                            pstyle.u32(P_FONT_COLOR, color);
                        }
                        decls.push(Decl { oid: pstyle_oid, jcid: JCID_PROP_SET | J_STYLE, props: pstyle.finish() });
                    }
                    decls.push(Decl { oid: text_oid, jcid: JCID_PROP_SET | J_RICH_TEXT, props: text.finish() });
                    let mut style = Build::default();
                    if !has_paragraph_style || line.bold {
                        style.bool(P_BOLD, line.bold);
                    }
                    if !has_paragraph_style || line.italic {
                        style.bool(P_ITALIC, line.italic);
                    }
                    if line.underline {
                        style.bool(P_UNDERLINE, true);
                    }
                    if line.strike {
                        style.bool(P_STRIKE, true);
                    }
                    if line.superscript {
                        style.bool(P_SUPERSCRIPT, true);
                    }
                    if line.subscript {
                        style.bool(P_SUBSCRIPT, true);
                    }
                    if let Some(font) = &line.font {
                        style.text(P_FONT, font);
                    }
                    if let Some(size) = line.font_size {
                        style.u16(P_FONT_SIZE, size);
                    }
                    if let Some(color) = line.color {
                        style.u32(P_FONT_COLOR, color);
                    }
                    if let Some(highlight) = line.highlight {
                        style.u32(P_HIGHLIGHT, highlight);
                    }
                    decls.push(Decl { oid: style_oid, jcid: JCID_PROP_SET | J_STYLE, props: style.finish() });
                }
                for (n, attachment) in attachments.iter().enumerate() {
                    let content_index = lines.len() + n;
                    let element_oid = ((4 + content_index * 3) as u32) << 8 | 1;
                    let content_oid = ((5 + content_index * 3) as u32) << 8 | 1;
                    let container_oid = ((6 + content_index * 3) as u32) << 8 | 1;
                    let guid = One::guid(u32::from(128u8.wrapping_add(next_file)));
                    next_file = next_file.wrapping_add(1);
                    let reference = attachment.reference.clone().unwrap_or_else(|| format!("<ifndf>{guid}"));
                    let jcid = match attachment.kind {
                        AttachmentKind::Picture => 0x0008_0039, // PictureContainer
                        AttachmentKind::File => 0x0008_0036,    // EmbeddedFileContainer
                    };
                    file_decls.push(FileDecl { oid: container_oid, reference, extension: attachment.extension.clone(), jcid });
                    if let Some(bytes) = &attachment.bytes {
                        file_data.push(one.file_data(guid, bytes));
                    }

                    let mut element = Build::default();
                    element.objects(P_CONTENT_CHILDREN, &[content_oid]);
                    One::element_common(&mut element, AUTHOR_OID);
                    decls.push(Decl { oid: element_oid, jcid: JCID_PROP_SET | J_OUTLINE_ELEMENT, props: element.finish() });
                    let mut content = Build::default();
                    match attachment.kind {
                        AttachmentKind::Picture => {
                            content.text(0x1C00_1DD7, &attachment.name);
                            content.text(0x1C00_1E58, &attachment.alt);
                            if let Some((width, height)) = attachment.size {
                                content.u32(0x1400_34CD, width.to_bits()); // PictureWidth
                                content.u32(0x1400_34CE, height.to_bits()); // PictureHeight
                            }
                            content.object(0x2000_1C3F, container_oid);
                            decls.push(Decl { oid: content_oid, jcid: 0x0006_0011, props: content.finish() });
                        }
                        AttachmentKind::File => {
                            content.text(0x1C00_1D9C, &attachment.name);
                            content.u32(0x1400_1D7A, 0x5F00_0000); // LastModifiedTime
                            content.object(0x2000_1D9B, container_oid);
                            decls.push(Decl { oid: content_oid, jcid: 0x0006_0035, props: content.finish() });
                        }
                    }
                }
                // The author the elements cite, declared in the page's own space.
                decls.push(Decl { oid: AUTHOR_OID, jcid: 0x0012_0001, props: Build::default().finish() });
                let list = if self.stale_section_metadata {
                    let meta_oid = ((0x8000 + gosid as u32) << 8) | 1; // far from the line ids
                    let mut meta = Build::default();
                    meta.text(P_CACHED_TITLE, title);
                    meta.u64(P_CREATED, SYNTHETIC_TIME);
                    meta.u32(P_PAGE_LEVEL, u32::from(*level));
                    decls.push(Decl { oid: meta_oid, jcid: JCID_PROP_SET | J_PAGE_META, props: meta.finish() });
                    let group = one.group_with_files(&decls, &file_decls, &[]);
                    one.space_from_group(gosid, group, &[(manifest_oid, 1), (meta_oid, 2)], false)
                } else if self.page_history {
                    let meta_oid = ((0x8000 + gosid as u32) << 8) | 1;
                    let mut meta = Build::default();
                    meta.text(P_CACHED_TITLE, title);
                    meta.u32(P_PAGE_LEVEL, u32::from(*level));
                    meta.u64(P_CREATED, SYNTHETIC_TIME);
                    meta.data(0x1C00_1C30, &One::guid(u32::from(gosid)).0);
                    decls.push(Decl { oid: meta_oid, jcid: J_PAGE_META, props: meta.finish() });
                    let base = one.group_with_files(&decls, &file_decls, &[]);
                    one.page_with_history(gosid, base, manifest_oid, meta_oid, outline_oid, &element_oids)
                } else {
                    // Every page space has its own metadata root (role 2), as OneNote writes one.
                    let meta_oid = ((0x8000 + gosid as u32) << 8) | 1; // far from the line ids
                    let mut meta = Build::default();
                    meta.text(P_CACHED_TITLE, title);
                    meta.u32(P_PAGE_LEVEL, u32::from(*level));
                    meta.u64(P_CREATED, SYNTHETIC_TIME);
                    meta.data(0x1C00_1C30, &One::guid(u32::from(gosid)).0); // NotebookManagementEntityGuid
                    decls.push(Decl { oid: meta_oid, jcid: J_PAGE_META, props: meta.finish() });
                    let group = one.group_with_files(&decls, &file_decls, &[]);
                    one.space_from_group(gosid, group, &[(manifest_oid, 1), (meta_oid, 2)], false)
                };
                spaces.push((gosid, list));
            }
            // The section space: the section node, one page series, and the page metadata.
            let (section_oid, series_oid) = (0x0000_0101, 0x0000_0201);
            let meta_oids: Vec<u32> = (0..self.pages.len()).map(|i| ((3 + i) as u32) << 8 | 1).collect();
            let space_ids: Vec<u32> = (0..self.pages.len()).map(|i| ((10 + i) as u32) << 8 | 1).collect();
            let mut decls = Vec::new();
            let mut section = Build::default();
            section.objects(P_ELEMENT_CHILDREN, &[series_oid]);
            section.u64(P_CREATED, SYNTHETIC_TIME); // TopologyCreationTimeStamp (a FILETIME)
            decls.push(Decl { oid: section_oid, jcid: JCID_PROP_SET | J_SECTION, props: section.finish() });
            let mut series = Build::default();
            series.spaces(P_CHILD_SPACES, &space_ids);
            let mut cached_meta_oids = meta_oids.clone();
            if self.stale_section_metadata && cached_meta_oids.len() > 1 {
                // A repeated reference displaces a page's cached metadata.
                cached_meta_oids[1] = cached_meta_oids[0];
                cached_meta_oids.rotate_right(1);
            }
            series.objects(P_META_ABOVE, &cached_meta_oids);
            decls.push(Decl { oid: series_oid, jcid: JCID_PROP_SET | J_PAGE_SERIES, props: series.finish() });
            for (i, (title, level, _, _)) in self.pages.iter().enumerate() {
                let mut meta = Build::default();
                meta.text(P_CACHED_TITLE, title);
                meta.u64(P_CREATED, SYNTHETIC_TIME);
                meta.u32(P_PAGE_LEVEL, u32::from(*level));
                decls.push(Decl { oid: meta_oids.get(i).copied().unwrap_or(0), jcid: JCID_PROP_SET | J_PAGE_META, props: meta.finish() });
            }
            // The page spaces are named by compact id, so their identities join the table.
            let extra: Vec<u32> = (0..self.pages.len()).map(|i| (10 + i) as u32).collect();
            // Every section has a metadata root (role 2), as OneNote writes one; the colour is optional.
            // Keep the section metadata root outside the page metadata identity range.
            let metadata_oid = ((3 + self.pages.len()) as u32) << 8 | 1;
            let mut metadata = Build::default();
            // SchemaRevisionInOrderToRead and ...ToWrite ([MS-ONE] 2.2.x): required on a section.
            metadata.u32(0x1400_1D82, 1);
            metadata.u32(0x1400_348B, 1);
            if let Some(color) = self.color {
                metadata.u32(crate::toc::NOTEBOOK_COLOR_COMPATIBILITY_ID, color);
            }
            decls.push(Decl { oid: metadata_oid, jcid: JCID_PROP_SET | 0x0031, props: metadata.finish() });
            let section_list = one.space_with_metadata(1, &decls, section_oid, metadata_oid, &extra);
            spaces.insert(0, (1, section_list));
            one.finish(&spaces, 1, file_data)
        }
    }

    /// One synthetic notebook TOC, with colors and stable identities for import tests.
    #[derive(Default)]
    pub struct Toc {
        color: Option<u32>,
        sections: Vec<(String, Option<Guid>, Option<u32>)>,
    }

    impl Toc {
        pub fn new() -> Toc {
            Toc::default()
        }

        pub fn with_color(mut self, color: u32) -> Toc {
            self.color = Some(color);
            self
        }

        pub fn section(mut self, filename: &str, identity: Guid, color: Option<u32>) -> Toc {
            self.sections.push((filename.to_string(), Some(identity), color));
            self
        }

        /// Adds a synthetic TOC entry that can only be matched by its filename.
        pub fn section_without_identity(mut self, filename: &str, color: Option<u32>) -> Toc {
            self.sections.push((filename.to_string(), None, color));
            self
        }

        pub fn finish(self) -> Vec<u8> {
            const TOC_CHILDREN: u32 = 0x2400_1CF6;
            const FILE_IDENTITY: u32 = 0x1C00_1D94;
            const FOLDER_CHILD_FILENAME: u32 = 0x1C00_1D6B;
            const ORDERING_ID: u32 = 0x1400_1CB9;

            let mut one = One::new();
            one.file_type = FILE_TYPE_TOC;
            one.file_identity = One::guid(0x78);
            let root_oid = 0x0000_0101;
            let entry_oids: Vec<u32> = (0..self.sections.len()).map(|i| ((i as u32 + 2) << 8) | 1).collect();
            let mut declarations = Vec::new();
            let mut root = Build::default();
            root.objects(TOC_CHILDREN, &entry_oids);
            if let Some(color) = self.color {
                root.u32(crate::toc::NOTEBOOK_COLOR_COMPATIBILITY_ID, color);
            }
            declarations.push(Decl { oid: root_oid, jcid: JCID_PROP_SET | 0x0001, props: root.finish() });
            for (index, ((filename, identity, color), oid)) in self.sections.iter().zip(entry_oids).enumerate() {
                let mut entry = Build::default();
                if let Some(identity) = identity {
                    entry.data(FILE_IDENTITY, &identity.0);
                }
                entry.text(FOLDER_CHILD_FILENAME, filename);
                entry.u32(ORDERING_ID, index as u32);
                if let Some(color) = color {
                    entry.u32(crate::toc::NOTEBOOK_COLOR_COMPATIBILITY_ID, *color);
                }
                declarations.push(Decl { oid, jcid: JCID_PROP_SET | 0x0001, props: entry.finish() });
            }
            let space = one.space(1, &declarations, root_oid);
            one.finish(&[(1, space)], 1, Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::props::Property;
    #[test]
    fn the_file_data_footer_counts_padding_from_the_start_of_the_structure() {
        // Seen in real files: a structure at an odd offset, padded to 8 from its own start.
        assert_eq!(file_data_footer_at(352_865, 19_731), 372_633);
        assert_eq!(file_data_footer_at(1024, 4), 1024 + 40);
        assert_eq!(file_data_footer_at(1024, 12), 1024 + 48);
    }

    #[test]
    fn a_reference_follows_the_table_of_the_group_that_declared_it() {
        // Two groups reuse index 1 for different GUIDs. One merged table would send a
        // reference made in the first group to the second group's object.
        let (a, b) = (Guid([1; 16]), Guid([2; 16]));
        let mut space = ObjectSpace::default();
        let mut first = GlobalIds::default();
        first.by_index.insert(1, a);
        let mut second = GlobalIds::default();
        second.by_index.insert(1, b);
        let make = || PropertySet { properties: vec![Property { id: 7, value: Value::ObjectIds(vec![CompactId { n: 3, index: 1 }]) }] };
        let (mut from_first, mut from_second) = (make(), make());
        space.rebase(&mut from_first, &first);
        space.rebase(&mut from_second, &second);
        let (x, y) = (from_first.object_ids(7)[0], from_second.object_ids(7)[0]);
        assert_eq!(space.identity(x), Some(ExtendedGuid { guid: a, n: 3 }));
        assert_eq!(space.identity(y), Some(ExtendedGuid { guid: b, n: 3 }));
    }

    use super::build::{Decl, JCID_PROP_SET, One};
    use super::*;
    use crate::props::tests_support::Build;

    fn simple() -> Vec<u8> {
        let mut one = One::new();
        let mut title = Build::default();
        title.text(0x1C00_1CF3, "My page");
        let mut child = Build::default();
        child.u32(0x1400_1DFF, 2);
        let decls = vec![
            Decl { oid: 0x0000_0101, jcid: JCID_PROP_SET | 0x0007, props: title.finish() },
            Decl { oid: 0x0000_0201, jcid: JCID_PROP_SET | 0x000B, props: child.finish() },
        ];
        let space = one.space(1, &decls, 0x0000_0101);
        one.finish(&[(1, space)], 1, Vec::new())
    }

    #[test]
    fn reads_the_header_of_a_section_file() {
        let data = simple();
        let h = read_header(&data).expect("header");
        assert_eq!(h.file_type, FILE_TYPE_ONE);
        assert_eq!(h.transactions, 1);
        assert_eq!(h.expected_length, data.len() as u64, "the header's length matches the file");
    }

    fn onestore_crc32(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        !crc
    }

    #[test]
    fn transaction_log_sentinel_checksums_the_prior_entries() {
        assert_eq!(onestore_crc32(b"123456789"), 0xCBF4_3926);

        let data = simple();
        let header = read_header(&data).expect("header");
        let log = slice(&data, header.transaction_log.stp, header.transaction_log.cb, "test transaction log").expect("log");
        let entries_end = log.len() - 12;
        let sentinel_start = entries_end - 8;
        assert_eq!(u32::from_le_bytes(log[sentinel_start..sentinel_start + 4].try_into().expect("sentinel srcID")), 1);

        let expected = onestore_crc32(&log[..sentinel_start]);
        let actual = u32::from_le_bytes(log[sentinel_start + 4..entries_end].try_into().expect("sentinel checksum"));
        assert_eq!(actual, expected, "the sentinel stores the CRC of earlier transaction entries");
    }

    #[test]
    fn a_table_of_contents_file_is_named_as_such() {
        let mut data = simple();
        data.splice(0..16, FILE_TYPE_TOC.0);
        assert!(matches!(read_header(&data), Err(OneError::NotesetFile)));
        assert!(matches!(read(&data), Err(OneError::NotesetFile)));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(matches!(read_header(&[]), Err(OneError::NotASection(_))));
        assert!(matches!(read_header(&[0; 2048]), Err(OneError::NotASection(_))));
        let mut wrong_format = simple();
        wrong_format.splice(48..64, [0u8; 16]);
        assert!(matches!(read_header(&wrong_format), Err(OneError::NotASection(_))));
        // A section in OneNote's OneDrive packaging is named for what it is (issue #19).
        let mut packaged = simple();
        packaged.splice(48..64, crate::guid::FILE_FORMAT_PACKAGED.0);
        assert_eq!(read_header(&packaged).err(), Some(OneError::Packaged));
        // Read in full, it is taken to the packaging reader, which finds no package after
        // this header.
        assert!(matches!(read(&packaged), Err(OneError::PackagedUnreadable(_))));
    }

    #[test]
    fn reads_objects_and_their_property_sets() {
        let data = simple();
        let store = read(&data).expect("read");
        assert_eq!(store.spaces.len(), 1);
        let space = store.spaces.first().expect("a space");
        assert_eq!(space.objects.len(), 2);
        assert!(!space.encrypted);
        let root = space.content_root().expect("a content root");
        assert_eq!(root.kind(), 0x0007);
        assert_eq!(root.props().and_then(|p| p.text(0x1C00_1CF3)).as_deref(), Some("My page"));
        let other = space.objects.values().find(|o| o.kind() == 0x000B).expect("the second object");
        assert_eq!(other.props().and_then(|p| p.number(0x1400_1DFF)), Some(2));
        assert_eq!(store.root_space, space.id);
        assert!(store.space(space.id).is_some());
    }

    #[test]
    fn several_object_spaces_are_kept_with_the_root_first() {
        let mut one = One::new();
        let mut a = Build::default();
        a.u32(0x1400_1DFF, 10);
        let mut b = Build::default();
        b.u32(0x1400_1DFF, 20);
        let page = one.space(2, &[Decl { oid: 0x0000_0301, jcid: JCID_PROP_SET | 0x000B, props: b.finish() }], 0x0000_0301);
        let section = one.space(1, &[Decl { oid: 0x0000_0101, jcid: JCID_PROP_SET | 0x0007, props: a.finish() }], 0x0000_0101);
        let data = one.finish(&[(2, page), (1, section)], 1, Vec::new());
        let store = read(&data).expect("read");
        assert_eq!(store.spaces.len(), 2);
        assert_eq!(store.spaces.first().map(|s| s.id), Some(store.root_space), "the root object space comes first");
        assert_eq!(store.spaces.first().and_then(|s| s.content_root()).map(Object::kind), Some(0x0007));
    }

    #[test]
    fn reads_an_inserted_file_and_its_reference() {
        let mut one = One::new();
        let picture = b"\x89PNG\r\n\x1a\nnot really a picture";
        let guid = One::guid(0x5A);
        let node = one.file_data(guid, picture);
        let mut props = Build::default();
        props.u32(0x1400_1DFF, 1);
        let decls = vec![Decl { oid: 0x0000_0101, jcid: JCID_PROP_SET | 0x0011, props: props.finish() }];
        let space = one.space(1, &decls, 0x0000_0101);
        let data = one.finish(&[(1, space)], 1, vec![node]);
        let store = read(&data).expect("read");
        assert_eq!(store.file_data.len(), 1);
        let reference = format!("<ifndf>{guid}");
        assert_eq!(store.file_bytes(&data, &reference), Some(&picture[..]));
        assert_eq!(store.file_bytes(&data, "<file>abc.onebin"), None);
        assert_eq!(store.file_bytes(&data, "<invfdo>"), None);
        assert_eq!(store.file_bytes(&data, "<ifndf>{not-a-guid}"), None);
    }

    #[test]
    fn a_damaged_file_is_an_error_not_a_panic() {
        let good = simple();
        // Truncate at every 64th byte: nothing may panic.
        for cut in (1024..good.len()).step_by(64) {
            let _ = read(good.get(..cut).unwrap_or(&[]));
        }
        // Flip the root list pointer to nonsense.
        let mut bad = good.clone();
        bad.splice(172..180, u64::MAX.to_le_bytes());
        assert!(read(&bad).is_err());
        // Break a fragment's magic number.
        let mut no_magic = good.clone();
        let stp = u64::from_le_bytes(good.get(172..180).and_then(|b| <[u8; 8]>::try_from(b).ok()).unwrap_or([0; 8]));
        no_magic.splice(stp as usize..stp as usize + 8, [0u8; 8]);
        assert!(matches!(read(&no_magic), Err(OneError::Corrupt(_))));
        // A file that claims to be enormous.
        assert!(matches!(read_header(&good).map(|h| h.expected_length), Ok(n) if n > 1024));
    }

    #[test]
    fn junk_of_every_length_never_panics() {
        for len in [0usize, 1, 15, 16, 1023, 1024, 1025, 4096] {
            let _ = read(&vec![0u8; len]);
            let _ = read(&vec![0xFFu8; len]);
            let mut pattern: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let _ = read(&pattern);
            if pattern.len() >= 16 {
                pattern.splice(0..16, FILE_TYPE_ONE.0);
                let _ = read(&pattern);
            }
        }
    }

    #[test]
    fn chunk_references_decode_every_width() {
        // 2-byte compressed pointer, 1-byte compressed size: both multiplied by 8.
        let body = [2u8, 0, 3];
        let (c, len) = read_chunk_ref(&body, 2, 2).expect("ref");
        assert_eq!((c.stp, c.cb, len), (16, 24, 3));
        // A nil pointer stays nil rather than being multiplied.
        let nil = [0xFFu8, 0xFF, 0];
        let (c, _) = read_chunk_ref(&nil, 2, 2).expect("ref");
        assert_eq!(c.stp, u64::MAX);
        assert!(c.is_empty(64));
        assert!(ChunkRef { stp: 0, cb: 0 }.is_empty(64));
        assert!(read_chunk_ref(&[0], 0, 0).is_err());
    }

    #[test]
    fn an_encrypted_object_space_is_reported_not_read() {
        let mut one = One::new();
        let mut props = Build::default();
        props.u32(0x1400_1DFF, 1);
        let space = one.space_with(1, &[Decl { oid: 0x0000_0101, jcid: JCID_PROP_SET, props: props.finish() }], 0x0000_0101, true);
        let data = one.finish(&[(1, space)], 1, Vec::new());
        let store = read(&data).expect("read");
        let space = store.spaces.first().expect("a space");
        assert!(space.encrypted, "the password protected space is flagged");
        // Its property sets are not read: the specification says they must be left alone.
        assert!(space.objects.values().all(|o| o.props().is_some_and(|p| p.properties.is_empty())));
    }

    #[test]
    fn strings_in_storage_are_counted_in_characters() {
        let mut bytes = 3u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[b'o', 0, b'n', 0, b'e', 0]);
        let mut r = Reader::new(&bytes, "test");
        assert_eq!(string_in_storage(&mut r).as_deref(), Ok("one"));
        let mut short = Reader::new(&[9, 0, 0, 0, b'x', 0], "test");
        assert!(string_in_storage(&mut short).is_err());
    }

    /// One declaration naming an id its group's table does not hold: the section
    /// still reads, the other object stays, and the loss is counted as damaged.
    #[test]
    fn a_declaration_with_an_unknown_id_costs_that_object_not_the_section() {
        let mut one = One::new();
        let mut props = Build::default();
        props.u32(0x1400_1DFF, 1);
        let decls = vec![
            Decl { oid: 0x0000_0101, jcid: JCID_PROP_SET | 0x0007, props: props.finish() },
            Decl { oid: 0x0000_0201, jcid: JCID_PROP_SET | 0x000B, props: Build::default().finish() },
        ];
        let space = one.space_omitting_table_entry(1, &decls, 0x0000_0101, 2);
        let data = one.finish(&[(1, space)], 1, Vec::new());
        let store = read(&data).expect("the section still reads");
        let space = store.spaces.first().expect("a space");
        assert_eq!(space.objects.len(), 1, "only the resolvable object is kept");
        assert_eq!(space.damaged, 1);
        assert!(space.content_root().is_some(), "the root object survives");
    }
}
