//! Objektliste mit identischer Reihenfolge- und Löschsemantik wie `clean/objlist.c` (Schritt B3).
//!
//! Entscheidend für die Physik-Determinismus: `delete_object` sucht **rückwärts**
//! und ersetzt den Treffer durch das **letzte** Element (`swap_remove`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjList<T> {
    items: Vec<T>,
    max_count: usize,
    grow_size: usize,
}

impl<T> ObjList<T> {
    pub fn new(initial_max_count: usize, grow_size: usize) -> Self {
        Self {
            items: Vec::with_capacity(initial_max_count),
            max_count: initial_max_count,
            grow_size,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn max_count(&self) -> usize {
        self.max_count
    }

    pub fn grow_size(&self) -> usize {
        self.grow_size
    }

    pub fn as_slice(&self) -> &[T] {
        &self.items
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    /// Entspricht `pb_objlist_grow(list, grow_by)`.
    pub fn grow(&mut self, grow_by: usize) {
        let needed = self.items.len() + grow_by;
        if needed > self.max_count {
            if needed > self.items.capacity() {
                self.items.reserve(needed - self.items.capacity());
            }
            self.max_count = needed;
        }
    }

    /// Entspricht `pb_objlist_add_object(list, obj)`: liefert `0` bei vollem `max_count`,
    /// sonst die neue Anzahl.
    pub fn add_bounded(&mut self, obj: T) -> usize {
        if self.items.len() >= self.max_count {
            return 0;
        }
        self.items.push(obj);
        self.items.len()
    }

    /// Entspricht `objlist_class::Add(void*)`: wächst bei Bedarf um `grow_size`.
    pub fn add(&mut self, obj: T) -> usize {
        if self.items.len() == self.max_count {
            self.grow(self.grow_size);
        }
        self.add_bounded(obj)
    }

    /// Entspricht `pb_objlist_delete_object(list, obj)`: sucht rückwärts und führt `swap_remove` aus.
    pub fn delete(&mut self, obj: &T) -> bool
    where
        T: PartialEq,
    {
        for i in (0..self.items.len()).rev() {
            if &self.items[i] == obj {
                self.items.swap_remove(i);
                return true;
            }
        }
        false
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const OBJLIST_VEC: &str = include_str!("../../../tests/vectors/objlist.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn objlist_matches_all_1000_c_steps() {
        let lines = parse("objlist.vec", OBJLIST_VEC).unwrap();
        assert_eq!(lines.len(), 1000);
        let mut list = ObjList::new(4, 3);

        for rec in &lines {
            let op = rec.bits32("op")[0];
            let arg = rec.bits32("arg")[0];
            let want_ret = rec.bits32("ret")[0];
            let got_ret = match op {
                1 => list.add(arg) as u32,
                2 => u32::from(list.delete(&arg)),
                other => panic!("unbekannte Operation: {other}"),
            };
            assert_eq!(got_ret, want_ret, "{}:{} ret", rec.source, rec.line);
            assert_eq!(list.max_count() as u32, rec.bits32("cap")[0], "{}:{} cap", rec.source, rec.line);
            let want_len = rec.bits32("len")[0] as usize;
            assert_eq!(list.len(), want_len, "{}:{} len", rec.source, rec.line);
            if want_len > 0 {
                assert_eq!(list.as_slice(), rec.bits32("items").as_slice(), "{}:{} items", rec.source, rec.line);
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn add_bounded_stops_at_max_count() {
        let mut list = ObjList::new(2, 2);
        assert_eq!(list.add_bounded(10), 1);
        assert_eq!(list.add_bounded(20), 2);
        assert_eq!(list.add_bounded(30), 0);
        assert_eq!(list.as_slice(), &[10, 20]);
    }
}
