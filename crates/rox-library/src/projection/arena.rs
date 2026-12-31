use super::*;

pub(super) const CHUNK: usize = 65_536;

pub struct Arena {
    bytes: String,
    offsets: Vec<u32>,
}

impl Default for Arena {
    fn default() -> Self {
        Arena {
            bytes: String::new(),
            offsets: vec![0],
        }
    }
}

pub(super) fn note_arena_overflow() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        log::error!(
            "projection: the title arena hit its 4 GiB ceiling; \
             rows are being dropped and incremental updates fall back to a full reload"
        );
    });
}

impl Arena {
    pub(super) fn with_capacity(rows: usize, bytes: usize) -> Self {
        let mut offsets = Vec::with_capacity(rows + 1);
        offsets.push(0);

        Arena {
            bytes: String::with_capacity(bytes),
            offsets,
        }
    }

    /// How many strings it holds.
    pub(crate) fn count(&self) -> usize {
        self.offsets.len() - 1
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &str> {
        (0..self.count()).map(|i| self.get(i))
    }

    pub(crate) fn shrink_to_fit(&mut self) {
        self.bytes.shrink_to_fit();
        self.offsets.shrink_to_fit();
    }

    pub(super) fn checked_end(current: usize, added: usize) -> Option<u32> {
        u32::try_from(current.checked_add(added)?).ok()
    }

    pub(super) fn fits(&self, added: usize) -> bool {
        Self::checked_end(self.bytes.len(), added).is_some()
    }

    pub(super) fn bytes_len(&self) -> usize {
        self.bytes.len()
    }

    /// On false the caller must drop the whole row: the columns are positional, so a partial row
    /// shifts every row after it.
    pub(crate) fn push(&mut self, s: &str) -> bool {
        let Some(end) = Self::checked_end(self.bytes.len(), s.len()) else {
            note_arena_overflow();
            return false;
        };
        self.bytes.push_str(s);
        self.offsets.push(end);
        true
    }

    pub(super) fn push_folded(&mut self, s: &str) -> bool {
        if s.is_ascii() {
            if !self.fits(s.len()) {
                note_arena_overflow();
                return false;
            }
            self.bytes
                .extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            let folded = crate::fold::fold(s);
            if !self.fits(folded.len()) {
                note_arena_overflow();
                return false;
            }
            self.bytes.push_str(&folded);
        }
        self.offsets.push(self.bytes.len() as u32);
        true
    }

    pub(super) fn pop(&mut self) {
        if self.offsets.len() > 1 {
            self.offsets.pop();
            let end = *self.offsets.last().expect("the base offset always stays");
            self.bytes.truncate(end as usize);
        }
    }

    pub(super) fn is_blank(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn get(&self, i: usize) -> &str {
        &self.bytes[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }

    pub(crate) fn append(&mut self, other: &Arena) -> bool {
        let Some(_) = Self::checked_end(self.bytes.len(), other.bytes.len()) else {
            note_arena_overflow();
            return false;
        };
        let base = self.bytes.len() as u32;
        self.bytes.push_str(&other.bytes);
        self.offsets
            .extend(other.offsets[1..].iter().map(|o| o + base));
        true
    }

    pub fn heap_bytes(&self) -> usize {
        self.bytes.capacity() + self.offsets.capacity() * 4
    }
}

#[derive(Default)]
pub(super) struct Interner {
    fold: bool,
    /// Whether a value can hold several names, each then interned beside the value.
    names: bool,
    map: HashMap<Box<str>, u32>,
    pub(super) table: Vec<String>,
    variants: Vec<HashMap<String, u32>>,
    foreign_variants: Vec<HashMap<String, u32>>,
    pub(super) sorts: Vec<HashMap<String, u32>>,
    foreign: Vec<HashMap<String, u32>>,
    owned: Vec<bool>,
}

impl Interner {
    pub(super) fn folded(fold: bool) -> Self {
        Interner {
            fold,
            ..Default::default()
        }
    }

    /// As `folded`, for values that hold several names joined with "; ".
    pub(super) fn names(fold: bool) -> Self {
        Interner {
            names: true,
            ..Self::folded(fold)
        }
    }

    pub(super) fn intern(&mut self, s: &str, sort: &str) -> u32 {
        self.intern_row(s, sort, true)
    }

    // A plugin's casing and sort name are untrusted. They only count for a name none of the
    // user's own files or servers carry, so a plugin can't restyle or reorder the user's names.
    pub(super) fn intern_row(&mut self, s: &str, sort: &str, owned: bool) -> u32 {
        if self.names && s.contains(';') {
            for (name, sort) in crate::text_tags::paired(s, sort) {
                self.intern_one(name, sort, owned);
            }
        }

        self.intern_one(s, sort, owned)
    }

    fn intern_one(&mut self, s: &str, sort: &str, owned: bool) -> u32 {
        let sym = self.intern_name(s, 1, owned);
        self.owned[sym as usize] |= owned;

        if !sort.is_empty() {
            let votes = match owned {
                true => &mut self.sorts[sym as usize],
                false => &mut self.foreign[sym as usize],
            };
            *votes.entry(sort.to_string()).or_default() += 1;
        }
        sym
    }

    pub(super) fn splits(&self, s: &str) -> bool {
        self.names && s.contains(';')
    }

    fn intern_name(&mut self, s: &str, weight: u32, owned: bool) -> u32 {
        if self.fold {
            let key = s.to_lowercase();
            let sym = match self.map.get(key.as_str()) {
                Some(&sym) => sym,
                None => {
                    let sym = self.table.len() as u32;
                    self.map.insert(key.into_boxed_str(), sym);
                    self.table.push(s.to_string());
                    self.variants.push(HashMap::new());
                    self.foreign_variants.push(HashMap::new());
                    self.push_votes();
                    sym
                }
            };

            if weight > 0 {
                let casings = match owned {
                    true => &mut self.variants[sym as usize],
                    false => &mut self.foreign_variants[sym as usize],
                };
                *casings.entry(s.to_string()).or_default() += weight;
            }
            return sym;
        }
        if let Some(&sym) = self.map.get(s) {
            return sym;
        }
        let sym = self.table.len() as u32;
        self.map.insert(s.into(), sym);
        self.table.push(s.to_string());
        self.push_votes();
        sym
    }

    fn push_votes(&mut self) {
        self.sorts.push(HashMap::new());
        self.foreign.push(HashMap::new());
        self.owned.push(false);
    }

    /// The sort name a symbol shows, and whether only plugins gave it.
    pub(super) fn pick_sort(&self, sym: usize) -> (String, bool) {
        if let Some(sort) = weighted_pick(&self.sorts[sym]) {
            return (sort.clone(), false);
        }
        if self.owned[sym] {
            return (String::new(), false);
        }
        (
            weighted_pick(&self.foreign[sym])
                .cloned()
                .unwrap_or_default(),
            true,
        )
    }

    pub(super) fn elsewhere(&self, sym: usize) -> bool {
        !self.owned[sym]
    }

    pub(super) fn display(&self, sym: usize) -> &str {
        if self.fold {
            let casings = match self.owned[sym] {
                true => &self.variants[sym],
                false => &self.foreign_variants[sym],
            };
            weighted_pick(casings)
                .map(String::as_str)
                .unwrap_or(&self.table[sym])
        } else {
            &self.table[sym]
        }
    }

    pub(super) fn absorb(&mut self, other: &Interner) -> Vec<u32> {
        if !self.fold {
            return other
                .table
                .iter()
                .enumerate()
                .map(|(sym, s)| {
                    let mapped = self.intern_name(s, 1, true);
                    self.absorb_votes(mapped, other, sym);
                    mapped
                })
                .collect();
        }
        other
            .table
            .iter()
            .enumerate()
            .map(|(sym, s)| {
                let mut mapped = self.intern_name(s, 0, true);
                for (variant, &weight) in &other.variants[sym] {
                    mapped = self.intern_name(variant, weight, true);
                }
                for (variant, &weight) in &other.foreign_variants[sym] {
                    mapped = self.intern_name(variant, weight, false);
                }
                self.absorb_votes(mapped, other, sym);
                mapped
            })
            .collect()
    }

    fn absorb_votes(&mut self, sym: u32, other: &Interner, from: usize) {
        let sym = sym as usize;
        self.owned[sym] |= other.owned[from];

        for (sort, &weight) in &other.sorts[from] {
            *self.sorts[sym].entry(sort.clone()).or_default() += weight;
        }
        for (sort, &weight) in &other.foreign[from] {
            *self.foreign[sym].entry(sort.clone()).or_default() += weight;
        }
    }
}

pub(super) fn weighted_pick(counts: &HashMap<String, u32>) -> Option<&String> {
    counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(s, _)| s)
}

pub struct SymTable {
    pub strings: Vec<String>,
    pub lower: Vec<String>,
    pub sort: Vec<String>,
    pub sort_lower: Vec<String>,
    /// Marks the names only plugins carry, empty when there are none.
    pub elsewhere: Vec<bool>,
    /// The names inside each value that holds several, by symbol. Every name has a symbol of its
    /// own, whether or not some row holds it alone.
    pub parts: HashMap<u32, Box<[u32]>>,
}

impl From<Interner> for SymTable {
    fn from(mut interner: Interner) -> Self {
        let mut strings: Vec<String> = if interner.fold {
            (0..interner.table.len())
                .map(|sym| interner.display(sym).to_string())
                .collect()
        } else {
            std::mem::take(&mut interner.table)
        };
        strings.shrink_to_fit();
        let lower = strings.par_iter().map(|s| crate::fold::fold(s)).collect();

        let mut parts = HashMap::new();
        if interner.names {
            for (sym, value) in strings.iter().enumerate() {
                if let Some(held) = parts_of(value, sym as u32, interner.fold, &interner.map) {
                    parts.insert(sym as u32, held);
                }
            }
        }

        let sort: Vec<String> = (0..strings.len())
            .map(|sym| interner.pick_sort(sym).0)
            .collect();
        let elsewhere: Vec<bool> = match (0..strings.len()).any(|sym| interner.elsewhere(sym)) {
            true => (0..strings.len())
                .map(|sym| interner.elsewhere(sym))
                .collect(),
            false => Vec::new(),
        };
        let (sort, sort_lower) = if sort.iter().all(String::is_empty) {
            (Vec::new(), Vec::new())
        } else {
            let folded = sort.par_iter().map(|s| crate::fold::fold(s)).collect();
            (sort, folded)
        };
        SymTable {
            strings,
            lower,
            sort,
            sort_lower,
            elsewhere,
            parts,
        }
    }
}

/// The symbols of the names inside `value`, `None` for a value that is one name.
fn parts_of(value: &str, sym: u32, fold: bool, map: &HashMap<Box<str>, u32>) -> Option<Box<[u32]>> {
    if !value.contains(';') {
        return None;
    }

    let mut held: Vec<u32> = Vec::new();
    for name in crate::text_tags::list_parts(value) {
        let at = match fold {
            true => map.get(name.to_lowercase().as_str()),
            false => map.get(name),
        };
        if let Some(&at) = at
            && !held.contains(&at)
        {
            held.push(at);
        }
    }

    (!held.is_empty() && held != [sym]).then(|| held.into())
}

impl SymTable {
    pub(super) fn heap_bytes(&self) -> usize {
        self.strings
            .iter()
            .chain(self.lower.iter())
            .chain(self.sort.iter())
            .chain(self.sort_lower.iter())
            .map(|s| s.capacity() + 24)
            .sum::<usize>()
            + self
                .parts
                .values()
                .map(|held| held.len() * 4 + 24)
                .sum::<usize>()
    }

    /// The symbols of the names a value holds: its own for a value that is one name.
    pub fn held<'a>(&'a self, sym: &'a u32) -> &'a [u32] {
        match self.parts.get(sym) {
            Some(held) => held,
            None => std::slice::from_ref(sym),
        }
    }

    /// Whether a value holds several names, and so is no name itself.
    pub fn is_joined(&self, sym: u32) -> bool {
        self.parts.contains_key(&sym)
    }

    pub fn any_joined(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Notes the names inside a value just added, which are in the table already.
    pub(super) fn link_parts(&mut self, sym: u32, fold: bool, map: &HashMap<Box<str>, u32>) {
        if let Some(held) = parts_of(&self.strings[sym as usize], sym, fold, map) {
            self.parts.insert(sym, held);
        }
    }

    /// A joined value with no sort name of its own sorts by those of its names, so an album by
    /// two artists stays beside the first one's others.
    pub(super) fn sort_joined(&mut self) {
        let fills: Vec<(usize, String)> = self
            .parts
            .iter()
            .filter(|&(&sym, held)| {
                self.sort_name(sym as usize).is_empty()
                    && held
                        .iter()
                        .any(|&at| !self.sort_name(at as usize).is_empty())
            })
            .map(|(&sym, held)| {
                let names: Vec<&str> = held
                    .iter()
                    .map(|&at| match self.sort_name(at as usize) {
                        "" => self.strings[at as usize].as_str(),
                        sort => sort,
                    })
                    .collect();

                (sym as usize, names.join("; "))
            })
            .collect();

        for (sym, sort) in fills {
            self.set_sort(sym, &sort);
        }
    }

    /// The symbol shown as `name`. With `fold` any casing of it finds the symbol, since the
    /// tracks of every casing share one.
    pub fn find(&self, name: &str, fold: bool) -> Option<u32> {
        let exact = self.strings.iter().position(|shown| shown == name);
        let at = exact.or_else(|| {
            let name = fold.then(|| name.to_lowercase())?;
            self.strings
                .iter()
                .position(|shown| shown.to_lowercase() == name)
        })?;

        Some(at as u32)
    }

    /// Empty for a symbol the table doesn't have, as [`Self::sort_name`] is.
    pub fn name(&self, sym: usize) -> &str {
        self.strings.get(sym).map(String::as_str).unwrap_or("")
    }

    pub fn sort_name(&self, sym: usize) -> &str {
        self.sort.get(sym).map(String::as_str).unwrap_or("")
    }

    pub(super) fn sort_lowered(&self, sym: usize) -> &str {
        self.sort_lower.get(sym).map(String::as_str).unwrap_or("")
    }

    pub(super) fn lookup_key(&self, sym: usize, fold: bool) -> Box<str> {
        if fold {
            self.strings[sym].to_lowercase().into()
        } else {
            self.strings[sym].as_str().into()
        }
    }

    #[cfg(test)]
    pub(super) fn push_symbol(&mut self, display: &str, sort: &str) -> u32 {
        self.push_named(display, sort, false)
    }

    pub(super) fn push_named(&mut self, display: &str, sort: &str, elsewhere: bool) -> u32 {
        let sym = self.strings.len() as u32;

        if !self.elsewhere.is_empty() || elsewhere {
            self.elsewhere.resize(self.strings.len(), false);
            self.elsewhere.push(elsewhere);
        }

        if !self.sort.is_empty() || !sort.is_empty() {
            self.fill_sorts();
            self.sort.push(sort.to_string());
            self.sort_lower.push(crate::fold::fold(sort));
        }
        self.strings.push(display.to_string());
        self.lower.push(crate::fold::fold(display));
        sym
    }

    pub(super) fn adopt_sort(&mut self, sym: usize, sort: &str) -> bool {
        if sort.is_empty() || !self.sort_name(sym).is_empty() {
            return false;
        }
        self.set_sort(sym, sort);
        true
    }

    fn set_sort(&mut self, sym: usize, sort: &str) {
        self.fill_sorts();
        self.sort[sym] = sort.to_string();
        self.sort_lower[sym] = crate::fold::fold(sort);
    }

    /// Shows a symbol under another casing of its name. Folding ignores case, so its lookup key
    /// and folded form stay.
    pub(super) fn recase(&mut self, sym: usize, display: &str) -> bool {
        if self.strings[sym] == display {
            return false;
        }
        self.strings[sym] = display.to_string();
        self.lower[sym] = crate::fold::fold(display);
        true
    }

    pub(super) fn is_elsewhere(&self, sym: usize) -> bool {
        self.elsewhere.get(sym).copied().unwrap_or(false)
    }

    /// A shard's rows for a known symbol. An owned row takes the name over from plugins, so
    /// their sort name goes and the shard's own, or none, stands. A name only plugins carry
    /// takes a sort name from the meta tables over a plugin's.
    pub(super) fn settle_sort(
        &mut self,
        sym: usize,
        sort: &str,
        foreign: bool,
        owned: bool,
    ) -> bool {
        if owned && self.is_elsewhere(sym) {
            self.elsewhere[sym] = false;
            if self.sort_name(sym) == sort {
                return false;
            }
            self.set_sort(sym, sort);
            return true;
        }
        if self.is_elsewhere(sym) && !foreign && !sort.is_empty() && self.sort_name(sym) != sort {
            self.set_sort(sym, sort);
            return true;
        }
        if foreign && !self.is_elsewhere(sym) {
            return false;
        }
        self.adopt_sort(sym, sort)
    }

    pub(super) fn fill_from_meta(&mut self, meta: &HashMap<String, String>) -> usize {
        let mut filled = 0;
        for sym in 0..self.strings.len() {
            // A name only plugins carry takes the user's or a lookup's sort name over theirs.
            if self.is_elsewhere(sym) {
                if let Some(sort) = meta.get(&self.strings[sym]).filter(|s| !s.is_empty())
                    && self.sort_name(sym) != sort.as_str()
                {
                    let sort = sort.clone();
                    self.set_sort(sym, &sort);
                    filled += 1;
                }
                continue;
            }
            if !self.sort_name(sym).is_empty() {
                continue;
            }

            let Some(sort) = meta.get(&self.strings[sym]).cloned() else {
                continue;
            };
            if self.adopt_sort(sym, &sort) {
                filled += 1;
            }
        }
        filled
    }

    fn fill_sorts(&mut self) {
        if self.sort.len() < self.strings.len() {
            self.sort.resize(self.strings.len(), String::new());
            self.sort_lower.resize(self.strings.len(), String::new());
        }
    }

    pub fn sort_key(&self, sym: usize) -> &str {
        match self.sort_lower.get(sym) {
            Some(s) if !s.is_empty() => s,
            _ => &self.lower[sym],
        }
    }
}
