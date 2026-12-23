//! Reading UE5 engine structures from the dump: FName strings, the global object array, object paths
//! and the reflection data of structs (property chains). Offsets come from the build file
//! ([`UeLayout`]), never from code.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::build::UeLayout;
use crate::error::{Error, Result};
use crate::minidump::{Minidump, at as add, element, span};

/// Upper bound for the object count (the client has ~200k objects).
const MAX_OBJECTS: u64 = 16_000_000;
/// Upper bound for the length of a property chain or an outer chain.
const MAX_CHAIN: usize = 4096;
/// Name entries are at most 1023 characters (10-bit length).
const NAME_LEN_SHIFT: u16 = 6;

/// One object of the global object array.
#[derive(Debug, Clone, Copy)]
pub struct ObjectInfo {
    /// Address of the UObject.
    pub addr: u64,
    /// Address of its UClass.
    pub class: u64,
    /// Name (FName index, number).
    pub name: (u32, u32),
    /// Address of the outer object (0 for packages).
    pub outer: u64,
}

/// Engine access over one dump.
pub struct Ue<'d> {
    /// The dump.
    pub dump: &'d Minidump,
    /// The layout from the build file.
    pub layout: &'d UeLayout,
    names: RefCell<HashMap<u32, String>>,
    objects: RefCell<Option<Vec<ObjectInfo>>>,
}

impl std::fmt::Debug for Ue<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ue").finish_non_exhaustive()
    }
}

impl<'d> Ue<'d> {
    /// Engine access with the given layout.
    pub fn new(dump: &'d Minidump, layout: &'d UeLayout) -> Self {
        Self {
            dump,
            layout,
            names: RefCell::new(HashMap::new()),
            objects: RefCell::new(None),
        }
    }

    /// The plain string of an FName entry (without the number suffix).
    pub fn name_entry(&self, index: u32) -> Result<String> {
        if let Some(s) = self.names.borrow().get(&index) {
            return Ok(s.clone());
        }
        let block = u64::from(index >> 16);
        let offset = u64::from(index & 0xFFFF) * 2;
        let block_ptr = self.dump.u64(element(
            add(self.layout.names, self.layout.name_pool_blocks)?,
            block,
            8,
        )?)?;
        let entry = block_ptr
            .checked_add(offset)
            .ok_or_else(|| Error::invalid(block_ptr, "name entry address"))?;
        let header = self.dump.u16(entry)?;
        let len = u64::from(header >> NAME_LEN_SHIFT);
        let text = if header & 1 == 1 {
            let raw = self.dump.read(add(entry, 2)?, span(entry, len, 2)?)?;
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            String::from_utf16(&units)
                .map_err(|_| Error::invalid(entry, "wide name is not UTF-16"))?
        } else {
            // Narrow FName entries are Latin-1.
            self.dump
                .read(add(entry, 2)?, len)?
                .into_iter()
                .map(char::from)
                .collect()
        };
        self.names.borrow_mut().insert(index, text.clone());
        Ok(text)
    }

    /// The display form of an FName (`Name` or `Name_<number-1>`).
    pub fn name(&self, index: u32, number: u32) -> Result<String> {
        let base = self.name_entry(index)?;
        Ok(match number.checked_sub(1) {
            Some(n) => format!("{base}_{n}"),
            None => base,
        })
    }

    /// Reads an FName stored at `addr` (index then number).
    pub fn fname_at(&self, addr: u64) -> Result<String> {
        self.name(self.dump.u32(addr)?, self.dump.u32(add(addr, 4)?)?)
    }

    /// All objects of the global object array (read once, then cached).
    pub fn objects(&self) -> Result<Vec<ObjectInfo>> {
        if let Some(o) = self.objects.borrow().as_ref() {
            return Ok(o.clone());
        }
        let l = self.layout;
        let chunks = self.dump.u64(l.objects)?;
        let count = self.dump.i32(add(l.objects, l.objects_num_elements)?)?;
        let count =
            u64::try_from(count).map_err(|_| Error::invalid(l.objects, "negative object count"))?;
        if count > MAX_OBJECTS || l.objects_per_chunk == 0 {
            return Err(Error::invalid(l.objects, "object count out of range"));
        }
        let mut out = Vec::new();
        let mut chunk_cache = (u64::MAX, 0u64);
        for i in 0..count {
            let chunk = i / l.objects_per_chunk;
            if chunk_cache.0 != chunk {
                chunk_cache = (chunk, self.dump.u64(element(chunks, chunk, 8)?)?);
            }
            let item = element(chunk_cache.1, i % l.objects_per_chunk, l.object_item_size)?;
            let addr = self.dump.u64(add(item, l.object_item_object)?)?;
            if addr == 0 {
                continue;
            }
            let head = self.dump.read(addr, add(l.uobject_outer, 8)?)?;
            let rd = |off: u64| -> Result<u64> {
                let at = usize::try_from(off).map_err(|_| Error::invalid(addr, "offset"))?;
                let s = head
                    .get(at..at.saturating_add(8))
                    .ok_or_else(|| Error::invalid(addr, "object header"))?;
                Ok(u64::from_le_bytes(
                    s.try_into()
                        .map_err(|_| Error::invalid(addr, "object header"))?,
                ))
            };
            let name = rd(l.uobject_name)?;
            out.push(ObjectInfo {
                addr,
                class: rd(l.uobject_class)?,
                name: (
                    u32::try_from(name & 0xFFFF_FFFF).unwrap_or(0),
                    u32::try_from(name >> 32).unwrap_or(0),
                ),
                outer: rd(l.uobject_outer)?,
            });
        }
        *self.objects.borrow_mut() = Some(out.clone());
        Ok(out)
    }

    /// Name of the object at `addr`.
    pub fn object_name(&self, addr: u64) -> Result<String> {
        self.fname_at(add(addr, self.layout.uobject_name)?)
    }

    /// Full path (`/Package/Path.Object.Sub`) of the object at `addr`.
    pub fn object_path(&self, addr: u64) -> Result<String> {
        let mut parts = Vec::new();
        let mut at = addr;
        while at != 0 {
            if parts.len() > MAX_CHAIN {
                return Err(Error::invalid(addr, "outer chain too long"));
            }
            parts.push(self.object_name(at)?);
            at = self.dump.u64(add(at, self.layout.uobject_outer)?)?;
        }
        parts.reverse();
        let mut path = String::new();
        for (i, p) in parts.iter().enumerate() {
            match i {
                0 => path.push_str(p),
                1 => {
                    path.push('.');
                    path.push_str(p);
                }
                _ => {
                    path.push(if i == 2 { ':' } else { '.' });
                    path.push_str(p);
                }
            }
        }
        Ok(path)
    }

    /// The object with exactly this path.
    pub fn find_object(&self, path: &str) -> Result<u64> {
        let leaf = path.rsplit(['.', ':', '/']).next().unwrap_or(path);
        for o in self.objects()? {
            if self.name(o.name.0, o.name.1)? == leaf && self.object_path(o.addr)? == path {
                return Ok(o.addr);
            }
        }
        Err(Error::NotFound(format!("object {path}")))
    }

    /// The reflected struct `package.name` (a ScriptStruct or UserDefinedStruct).
    pub fn find_struct(&self, package: &str, name: &str) -> Result<u64> {
        self.find_object(&format!("{package}.{name}"))
    }

    /// Instances of the class named `class` or of its subclasses, excluding class default objects.
    pub fn instances_of(&self, class: &str) -> Result<Vec<u64>> {
        let mut out = Vec::new();
        for o in self.objects()? {
            if self.name(o.name.0, o.name.1)?.starts_with("Default__") {
                continue;
            }
            if self.class_is(o.class, class)? {
                out.push(o.addr);
            }
        }
        Ok(out)
    }

    fn class_is(&self, mut class: u64, wanted: &str) -> Result<bool> {
        for _ in 0..MAX_CHAIN {
            if class == 0 {
                return Ok(false);
            }
            if self.object_name(class)? == wanted {
                return Ok(true);
            }
            class = self.dump.u64(add(class, self.layout.ustruct_super)?)?;
        }
        Err(Error::invalid(class, "class chain too long"))
    }
}
