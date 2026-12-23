//! Synthetic minidumps for the tests: a sparse memory image with a fake module, a fake FNamePool,
//! object array, reflected structs and containers, written as a real minidump file. Nothing here comes
//! from a real dump.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    clippy::expect_used,
    dead_code,
    reason = "test helpers; not every test binary uses all of them"
)]

use std::collections::BTreeMap;
use std::path::Path;

pub const MODULE_BASE: u64 = 0x1_4000_0000;
pub const MODULE_SIZE: u64 = 0x10_0000;
pub const HEAP: u64 = 0x2_0000_0000;
pub const HEAP_SIZE: u64 = 0x40_0000;
pub const MODULE_NAME: &str = "RiseOnline-Win64-Shipping.exe";
pub const STAMP: u32 = 0x1234_5678;
pub const NAMES: u64 = MODULE_BASE + 0x1000;
pub const OBJECTS: u64 = MODULE_BASE + 0x2000;
/// Free module-global area for containers.
pub const GLOBALS: u64 = MODULE_BASE + 0x10000;

/// The UE layout section matching this fake engine (same values as the real build file).
pub const UE_LAYOUT: &str = r#"
name_pool_blocks = 0x10
objects_num_elements = 0x08
objects_per_chunk = 65536
object_item_size = 24
object_item_object = 8
uobject_class = 0x10
uobject_name = 0x18
uobject_outer = 0x20
ustruct_super = 0x40
ustruct_child_properties = 0x50
ustruct_properties_size = 0x58
ustruct_min_alignment = 0x5C
ffield_class = 0x08
ffield_next = 0x18
ffield_name = 0x20
ffieldclass_name = 0x08
property_array_dim = 0x30
property_element_size = 0x34
property_offset = 0x44
property_data = 0x70
property_data2 = 0x78
text_data_display_string = 0x20
datatable_row_struct = 0x28
datatable_row_map = 0x30
tset_size = 80
sharded_shards = 256
sharded_counter = 0x5000
"#;

/// Build file header for the fake module.
pub fn build_header() -> String {
    format!(
        "build = \"test\"\n[module]\nname = \"{MODULE_NAME}\"\ntime_date_stamp = {STAMP}\nsize_of_image = {MODULE_SIZE}\n[ue]\nnames = {NAMES}\nobjects = {OBJECTS}\n{UE_LAYOUT}\n"
    )
}

/// A sparse 64-bit memory image with a bump allocator in the heap region.
pub struct Mem {
    pub bytes: BTreeMap<u64, Vec<u8>>, // region start -> contents
    heap_next: u64,
    names: Vec<u8>,
    name_ids: BTreeMap<String, u32>,
    objects: Vec<u64>,
    classes: BTreeMap<String, u64>,
}

/// One property of a fake struct.
#[derive(Clone)]
pub enum P {
    Int(&'static str, u64),
    Byte(&'static str, u64),
    Float(&'static str, u64),
    Str(&'static str, u64),
    Bool(&'static str, u64),
    Name(&'static str, u64),
    Int64(&'static str, u64),
    Double(&'static str, u64),
    Enum8(&'static str, u64),
    Text(&'static str, u64),
    Object(&'static str, u64),
    SoftObject(&'static str, u64),
    ArrayOfStruct(&'static str, u64, u64), // name, offset, struct address
}

impl Default for Mem {
    fn default() -> Self {
        Self::new()
    }
}

impl Mem {
    pub fn new() -> Self {
        let mut bytes = BTreeMap::new();
        bytes.insert(MODULE_BASE, vec![0u8; MODULE_SIZE as usize]);
        bytes.insert(HEAP, vec![0u8; HEAP_SIZE as usize]);
        let mut m = Self {
            bytes,
            heap_next: HEAP + 0x1000,
            names: Vec::new(),
            name_ids: BTreeMap::new(),
            objects: Vec::new(),
            classes: BTreeMap::new(),
        };
        m.name("None");
        m
    }

    pub fn put(&mut self, addr: u64, data: &[u8]) {
        let (start, region) = self
            .bytes
            .range_mut(..=addr)
            .next_back()
            .expect("address in a region");
        let at = (addr - start) as usize;
        region[at..at + data.len()].copy_from_slice(data);
    }
    pub fn put_u16(&mut self, a: u64, v: u16) {
        self.put(a, &v.to_le_bytes());
    }
    pub fn put_u32(&mut self, a: u64, v: u32) {
        self.put(a, &v.to_le_bytes());
    }
    pub fn put_i32(&mut self, a: u64, v: i32) {
        self.put(a, &v.to_le_bytes());
    }
    pub fn put_u64(&mut self, a: u64, v: u64) {
        self.put(a, &v.to_le_bytes());
    }
    pub fn put_f32(&mut self, a: u64, v: f32) {
        self.put(a, &v.to_le_bytes());
    }

    pub fn alloc(&mut self, size: u64) -> u64 {
        let a = self.heap_next;
        self.heap_next = (a + size + 15) & !15;
        assert!(self.heap_next < HEAP + HEAP_SIZE);
        a
    }

    /// FName index of `s` (narrow entry in block 0 of the pool).
    pub fn name(&mut self, s: &str) -> u32 {
        if let Some(i) = self.name_ids.get(s) {
            return *i;
        }
        let index = (self.names.len() / 2) as u32;
        if s.chars().all(|c| (c as u32) < 256) {
            let header = (s.chars().count() as u16) << 6;
            self.names.extend_from_slice(&header.to_le_bytes());
            self.names.extend(s.chars().map(|c| c as u8));
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            let header = ((units.len() as u16) << 6) | 1;
            self.names.extend_from_slice(&header.to_le_bytes());
            for u in units {
                self.names.extend_from_slice(&u.to_le_bytes());
            }
        }
        if self.names.len() % 2 == 1 {
            self.names.push(0);
        }
        self.name_ids.insert(s.to_owned(), index);
        index
    }

    pub fn put_name(&mut self, a: u64, s: &str) {
        let i = self.name(s);
        self.put_u32(a, i);
        self.put_u32(a + 4, 0);
    }

    /// An FText at `a` whose text data holds `s` as its display string (ITextData + 0x20).
    pub fn put_ftext(&mut self, a: u64, s: &str) {
        let data = self.alloc(0x40);
        self.put_fstring(data + 0x20, s);
        self.put_u64(a, data);
    }

    /// A NUL-terminated UTF-16 FString header at `a`.
    pub fn put_fstring(&mut self, a: u64, s: &str) {
        if s.is_empty() {
            self.put(a, &[0u8; 16]);
            return;
        }
        let mut units: Vec<u16> = s.encode_utf16().collect();
        units.push(0);
        let p = self.alloc(units.len() as u64 * 2);
        for (i, u) in units.iter().enumerate() {
            self.put_u16(p + 2 * i as u64, *u);
        }
        self.put_u64(a, p);
        self.put_i32(a + 8, units.len() as i32);
        self.put_i32(a + 12, units.len() as i32);
    }

    /// A UObject with the given class, name and outer; registered in the object array.
    pub fn object(&mut self, size: u64, class: u64, name: &str, outer: u64) -> u64 {
        let o = self.alloc(size.max(0x60));
        self.put_u64(o + 0x10, class);
        self.put_name(o + 0x18, name);
        self.put_u64(o + 0x20, outer);
        self.objects.push(o);
        o
    }

    /// A class object (only its name and super matter here).
    pub fn class(&mut self, name: &str, sup: u64) -> u64 {
        if let Some(c) = self.classes.get(name) {
            return *c;
        }
        let c = self.object(0x80, 0, name, 0);
        self.put_u64(c + 0x40, sup);
        self.classes.insert(name.to_owned(), c);
        c
    }

    pub fn package(&mut self, path: &str) -> u64 {
        let cls = self.class("Package", 0);
        self.object(0x60, cls, path, 0)
    }

    fn field_class(&mut self, kind: &str) -> u64 {
        let key = format!("FieldClass:{kind}");
        if let Some(c) = self.classes.get(&key) {
            return *c;
        }
        let c = self.alloc(0x40);
        self.put_name(c + 8, kind);
        self.classes.insert(key, c);
        c
    }

    fn property(&mut self, kind: &str, name: &str, offset: u64, size: u32) -> u64 {
        let p = self.alloc(0x80);
        let fc = self.field_class(kind);
        self.put_u64(p + 0x08, fc);
        self.put_name(p + 0x20, name);
        self.put_u32(p + 0x30, 1);
        self.put_u32(p + 0x34, size);
        self.put_u32(p + 0x44, offset as u32);
        p
    }

    fn make_prop(&mut self, p: &P) -> u64 {
        match p {
            P::Int(n, o) => self.property("IntProperty", n, *o, 4),
            P::Byte(n, o) => self.property("ByteProperty", n, *o, 1),
            P::Float(n, o) => self.property("FloatProperty", n, *o, 4),
            P::Str(n, o) => self.property("StrProperty", n, *o, 16),
            P::Name(n, o) => self.property("NameProperty", n, *o, 8),
            P::Int64(n, o) => self.property("Int64Property", n, *o, 8),
            P::Double(n, o) => self.property("DoubleProperty", n, *o, 8),
            P::Text(n, o) => self.property("TextProperty", n, *o, 16),
            P::Object(n, o) => self.property("ObjectProperty", n, *o, 8),
            P::SoftObject(n, o) => self.property("SoftObjectProperty", n, *o, 40),
            P::Enum8(n, o) => {
                let a = self.property("ByteProperty", n, *o, 1);
                let enum_object = self.alloc(0x40);
                self.put_u64(a + 0x70, enum_object);
                a
            }
            P::Bool(n, o) => {
                let a = self.property("BoolProperty", n, *o, 1);
                self.put(a + 0x70, &[1, 0, 1, 0xFF]);
                a
            }
            P::ArrayOfStruct(n, o, s) => {
                let a = self.property("ArrayProperty", n, *o, 16);
                let size = u32::from_le_bytes(self.get(*s + 0x58, 4).try_into().unwrap());
                let inner = self.property("StructProperty", n, 0, size);
                self.put_u64(inner + 0x70, *s);
                self.put_u64(a + 0x78, inner);
                a
            }
        }
    }

    pub fn get(&self, addr: u64, len: usize) -> Vec<u8> {
        let (start, region) = self.bytes.range(..=addr).next_back().unwrap();
        let at = (addr - start) as usize;
        region[at..at + len].to_vec()
    }

    fn link_props(&mut self, owner: u64, props: &[P]) {
        let mut prev: Option<u64> = None;
        for p in props {
            let a = self.make_prop(p);
            match prev {
                None => self.put_u64(owner + 0x50, a),
                Some(q) => self.put_u64(q + 0x18, a),
            }
            prev = Some(a);
        }
    }

    /// A reflected struct `package.name` with the given size, alignment and properties.
    pub fn script_struct(
        &mut self,
        package: u64,
        name: &str,
        size: u32,
        align: u16,
        props: &[P],
    ) -> u64 {
        let cls = self.class("ScriptStruct", 0);
        let s = self.object(0x80, cls, name, package);
        self.put_u32(s + 0x58, size);
        self.put_u16(s + 0x5C, align);
        self.link_props(s, props);
        s
    }

    /// A UClass `name` (outer `package`) whose own properties are `props`.
    pub fn uclass(&mut self, package: u64, name: &str, sup: u64, size: u32, props: &[P]) -> u64 {
        let meta = self.class("Class", 0);
        let c = self.object(0x80, meta, name, package);
        self.put_u64(c + 0x40, sup);
        self.put_u32(c + 0x58, size);
        self.put_u16(c + 0x5C, 8);
        self.link_props(c, props);
        self.classes.insert(name.to_owned(), c);
        c
    }

    /// A `TArray` header at `header` over `elems` consecutive elements written by the caller.
    pub fn array_header(&mut self, header: u64, data: u64, n: i32) {
        self.put_u64(header, data);
        self.put_i32(header + 8, n);
        self.put_i32(header + 12, n);
    }

    /// A `TSet` header at `header` over `n` element slots at `data` with allocation bits `live`.
    pub fn set_header(&mut self, header: u64, data: u64, live: &[bool]) {
        let n = live.len() as i32;
        self.put_u64(header, data);
        self.put_i32(header + 8, n);
        self.put_i32(header + 12, n);
        let mut bits = [0u8; 16];
        for (i, l) in live.iter().enumerate() {
            if *l {
                bits[i / 8] |= 1 << (i % 8);
            }
        }
        self.put(header + 16, &bits);
        self.put_i32(header + 40, n);
        self.put_i32(header + 44, 128);
        self.put_i32(header + 48, -1);
        self.put_i32(header + 52, live.iter().filter(|l| !**l).count() as i32);
    }

    /// Writes the name pool and the object array; call once before `write`.
    pub fn finish(&mut self) {
        let block = self.alloc(self.names.len() as u64 + 16);
        let names = self.names.clone();
        self.put(block, &names);
        self.put_u64(NAMES + 0x10, block);
        let items = self.alloc(self.objects.len() as u64 * 24 + 24);
        let chunks = self.alloc(16);
        self.put_u64(chunks, items);
        for (i, o) in self.objects.clone().iter().enumerate() {
            self.put_u64(items + 24 * i as u64 + 8, *o);
        }
        self.put_u64(OBJECTS, chunks);
        self.put_i32(OBJECTS + 8, self.objects.len() as i32);
    }

    /// Writes a minidump (module list + memory64 list) of this memory.
    pub fn write(&self, path: &Path) {
        write_minidump(
            path,
            &self.bytes,
            &[(MODULE_NAME, MODULE_BASE, MODULE_SIZE as u32, STAMP)],
        );
    }
}

/// Writes a minimal minidump with the given regions and modules `(name, base, size, stamp)`.
pub fn write_minidump(
    path: &Path,
    regions: &BTreeMap<u64, Vec<u8>>,
    modules: &[(&str, u64, u32, u32)],
) {
    let mut f: Vec<u8> = Vec::new();
    let dir_rva = 32u32;
    f.extend_from_slice(&0x504D_444Du32.to_le_bytes());
    f.extend_from_slice(&0xA793u32.to_le_bytes());
    f.extend_from_slice(&2u32.to_le_bytes());
    f.extend_from_slice(&dir_rva.to_le_bytes());
    f.extend_from_slice(&[0u8; 16]);
    let dir_at = f.len();
    f.extend_from_slice(&[0u8; 24]);
    // Module list.
    let ml_rva = f.len() as u32;
    f.extend_from_slice(&(modules.len() as u32).to_le_bytes());
    let entries_at = f.len();
    f.extend(std::iter::repeat_n(0u8, 108 * modules.len()));
    for (i, (name, base, size, stamp)) in modules.iter().enumerate() {
        let name_rva = f.len() as u32;
        let units: Vec<u16> = format!("C:\\Game\\{name}").encode_utf16().collect();
        f.extend_from_slice(&((units.len() * 2) as u32).to_le_bytes());
        for u in units {
            f.extend_from_slice(&u.to_le_bytes());
        }
        let e = entries_at + 108 * i;
        f[e..e + 8].copy_from_slice(&base.to_le_bytes());
        f[e + 8..e + 12].copy_from_slice(&size.to_le_bytes());
        f[e + 16..e + 20].copy_from_slice(&stamp.to_le_bytes());
        f[e + 20..e + 24].copy_from_slice(&name_rva.to_le_bytes());
    }
    let ml_size = f.len() as u32 - ml_rva;
    // Memory64 list.
    let m_rva = f.len() as u32;
    let base_rva = f.len() as u64 + 16 + 16 * regions.len() as u64;
    f.extend_from_slice(&(regions.len() as u64).to_le_bytes());
    f.extend_from_slice(&base_rva.to_le_bytes());
    for (start, data) in regions {
        f.extend_from_slice(&start.to_le_bytes());
        f.extend_from_slice(&(data.len() as u64).to_le_bytes());
    }
    for data in regions.values() {
        f.extend_from_slice(data);
    }
    let m_size = (16 + 16 * regions.len()) as u32;
    let dir = [(4u32, ml_size, ml_rva), (9u32, m_size, m_rva)];
    for (i, (k, s, r)) in dir.iter().enumerate() {
        let at = dir_at + 12 * i;
        f[at..at + 4].copy_from_slice(&k.to_le_bytes());
        f[at + 4..at + 8].copy_from_slice(&s.to_le_bytes());
        f[at + 8..at + 12].copy_from_slice(&r.to_le_bytes());
    }
    std::fs::write(path, f).unwrap();
}

/// A small schema used by the tests.
pub const SCHEMA: &str = "-- table T_ITEM rootpage=2\nCREATE TABLE T_ITEM (Num INTEGER PRIMARY KEY, Name TEXT, Kind INTEGER, Rate REAL, Extra INTEGER);\nCREATE TABLE T_ARR (Id INTEGER, Code INTEGER);\nCREATE TABLE T_IDX (Id INTEGER, Description TEXT);\nCREATE TABLE T_NEVER (a INTEGER);\n";
