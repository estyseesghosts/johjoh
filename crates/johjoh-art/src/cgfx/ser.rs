//! The CGFX layout engine: objects are flat lists of typed fields with the C
//! natural alignment; an object's child objects are laid out right after it,
//! depth first, in field order; pointers are relative to the field holding
//! them; strings and raw data (textures, vertex and index buffers, LUTs) go to
//! two de-duplicated tables after the tree. This is the layout skyfloogle/
//! pycgfx (MIT) produces, kept exactly so a banner can be compared byte for
//! byte with one that was tested on hardware.

use std::collections::HashMap;
use std::rc::Rc;

pub type Id = usize;

#[derive(Clone, Debug)]
pub enum F {
    I32(i32),
    U32(u32),
    I16(i16),
    U16(u16),
    I8(i8),
    U8(u8),
    Bool(bool),
    F32(f32),
    Sig(&'static [u8; 4]),
    /// Relative pointer to a string in the string table.
    Str(String),
    /// Length, then a relative pointer into the IMAG block (0 when empty).
    Bytes(Rc<Vec<u8>>),
    /// Relative pointer to an object laid out here, after this one.
    Child(Id),
    /// Relative pointer to an object laid out elsewhere (0 when none).
    Ref(Option<Id>),
    /// A null pointer / zero word.
    Null,
    Pad(usize),
}

impl F {
    fn size_align(&self) -> (usize, usize) {
        match self {
            F::I32(_) | F::U32(_) | F::F32(_) | F::Str(_) | F::Child(_) | F::Ref(_) | F::Null => (4, 4),
            F::Bytes(_) => (8, 4),
            F::I16(_) | F::U16(_) => (2, 2),
            F::I8(_) | F::U8(_) | F::Bool(_) => (1, 1),
            F::Sig(_) => (4, 1),
            F::Pad(n) => (*n, 1),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Obj {
    pub fields: Vec<F>,
    offset: usize,
}

impl Obj {
    pub fn size(&self) -> usize {
        let mut o = 0usize;
        for f in &self.fields {
            let (s, a) = f.size_align();
            o = o.div_ceil(a) * a + s;
        }
        o
    }
}

/// An ordered, de-duplicated table of strings or data blobs.
#[derive(Default)]
struct Table {
    order: Vec<Vec<u8>>,
    pos: HashMap<Vec<u8>, usize>,
    total: usize,
    padding: usize,
    offset: usize,
}

impl Table {
    fn add(&mut self, s: Vec<u8>) {
        if !self.pos.contains_key(&s) {
            self.pos.insert(s.clone(), self.total);
            self.total += s.len();
            self.order.push(s);
        }
    }
    fn prepare(&mut self, offset: usize) -> usize {
        self.offset = offset;
        self.padding = ((16 - (offset + self.total) % 16) % 16) ^ 8;
        self.total += self.padding;
        offset + self.total
    }
    fn get(&self, s: &[u8]) -> usize {
        self.offset + self.pos[s]
    }
    fn write(&self, out: &mut Vec<u8>) {
        for s in &self.order {
            out.extend_from_slice(s);
        }
        out.extend(std::iter::repeat_n(0u8, self.padding));
    }
}

fn str_key(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

fn data_key(d: &[u8]) -> Vec<u8> {
    let mut v = d.to_vec();
    v.resize(d.len().div_ceil(16) * 16, 0);
    v
}

#[derive(Default)]
pub struct Arena {
    pub objs: Vec<Obj>,
}

impl Arena {
    pub fn add(&mut self, fields: Vec<F>) -> Id {
        self.objs.push(Obj { fields, offset: 0 });
        self.objs.len() - 1
    }
    pub fn get_mut(&mut self, id: Id) -> &mut Obj {
        &mut self.objs[id]
    }

    fn prepare(&mut self, id: Id, offset: usize, strings: &mut Table, imag: &mut Table) -> usize {
        self.objs[id].offset = offset;
        let mut offset = offset + self.objs[id].size();
        let fields = self.objs[id].fields.clone();
        for f in &fields {
            match f {
                F::Child(c) => offset = self.prepare(*c, offset, strings, imag),
                F::Str(s) => strings.add(str_key(s)),
                F::Bytes(b) => imag.add(data_key(b)),
                _ => {}
            }
        }
        offset
    }

    fn write(&self, id: Id, strings: &Table, imag: &Table, out: &mut Vec<u8>) {
        let obj = &self.objs[id];
        let base = obj.offset;
        let start = out.len();
        let mut o = 0usize;
        for f in &obj.fields {
            let (s, a) = f.size_align();
            let aligned = o.div_ceil(a) * a;
            out.extend(std::iter::repeat_n(0u8, aligned - o));
            o = aligned;
            let here = (base + o) as i64;
            let rel = |target: usize| ((target as i64 - here) as i32).to_le_bytes();
            match f {
                F::I32(v) => out.extend(v.to_le_bytes()),
                F::U32(v) => out.extend(v.to_le_bytes()),
                F::I16(v) => out.extend(v.to_le_bytes()),
                F::U16(v) => out.extend(v.to_le_bytes()),
                F::I8(v) => out.extend(v.to_le_bytes()),
                F::U8(v) => out.push(*v),
                F::Bool(v) => out.push(*v as u8),
                F::F32(v) => out.extend(v.to_le_bytes()),
                F::Sig(s) => out.extend_from_slice(*s),
                F::Str(s) => out.extend(rel(strings.get(&str_key(s)))),
                F::Bytes(b) => {
                    out.extend((b.len() as u32).to_le_bytes());
                    if b.is_empty() {
                        out.extend(0u32.to_le_bytes());
                    } else {
                        let here = here + 4;
                        out.extend(((imag.get(&data_key(b)) as i64 - here) as i32).to_le_bytes());
                    }
                }
                F::Child(c) => out.extend(rel(self.objs[*c].offset)),
                F::Ref(Some(c)) => out.extend(rel(self.objs[*c].offset)),
                F::Ref(None) | F::Null => out.extend(0u32.to_le_bytes()),
                F::Pad(n) => out.extend(std::iter::repeat_n(0u8, *n)),
            }
            o += s;
        }
        debug_assert_eq!(out.len() - start, obj.size());
        for f in &obj.fields {
            if let F::Child(c) = f {
                self.write(*c, strings, imag, out);
            }
        }
    }

    /// Lay out and write the whole file. `root` is the inline CGFX header +
    /// DATA block at offset 0; `set_sizes(arena, file_size, section_size,
    /// has_imag)` patches the header's size fields before writing.
    pub fn finish(mut self, root: Id, set_sizes: impl FnOnce(&mut Arena, usize, usize, bool)) -> Vec<u8> {
        let (mut strings, mut imag) = (Table::default(), Table::default());
        let offset = self.prepare(root, 0, &mut strings, &mut imag);
        let mut offset = strings.prepare(offset);
        let section_size = offset - 0x14;
        let has_imag = !imag.order.is_empty();
        if has_imag {
            offset += 8;
        }
        let file_size = imag.prepare(offset);
        set_sizes(&mut self, file_size, section_size, has_imag);
        let mut out = Vec::with_capacity(file_size);
        self.write(root, &strings, &imag, &mut out);
        strings.write(&mut out);
        if has_imag {
            out.extend_from_slice(b"IMAG");
            out.extend((imag.total as u32).to_le_bytes());
            imag.write(&mut out);
        }
        out
    }
}
