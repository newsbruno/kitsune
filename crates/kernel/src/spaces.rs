//! The spaces of a world, in order. A copy shares every space until one of the two changes it, so keeping the world
//! as it was while a batch is tried costs the space the batch changes, not the world.
use serde_json::{Map, Value as J};
use std::ops::{Index, IndexMut};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Spaces(Vec<(Arc<String>, Arc<J>)>);

impl Spaces {
    pub fn new() -> Spaces {
        Spaces::default()
    }
    fn at(&self, name: &str) -> Option<usize> {
        self.0.iter().position(|s| s.0.as_str() == name)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn contains_key(&self, name: &str) -> bool {
        self.at(name).is_some()
    }
    pub fn get(&self, name: &str) -> Option<&J> {
        self.at(name).map(|i| &*self.0[i].1)
    }
    /// A space as it is held, to tell later whether it is still the same one.
    pub fn held(&self, name: &str) -> Option<&Arc<J>> {
        self.at(name).map(|i| &self.0[i].1)
    }
    /// Puts a space in the place of the one held under its name, sharing it.
    pub fn hold(&mut self, name: &str, space: Arc<J>) {
        if let Some(i) = self.at(name) {
            self.0[i].1 = space;
        }
    }
    /// The space, to be changed: it stops being shared with copies of this world.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut J> {
        self.at(name).map(|i| Arc::make_mut(&mut self.0[i].1))
    }
    pub fn insert(&mut self, name: String, space: J) -> Option<J> {
        match self.at(&name) {
            Some(i) => Some(Arc::unwrap_or_clone(std::mem::replace(&mut self.0[i].1, Arc::new(space)))),
            None => {
                self.0.push((Arc::new(name), Arc::new(space)));
                None
            }
        }
    }
    pub fn shift_remove(&mut self, name: &str) -> Option<J> {
        self.at(name).map(|i| Arc::unwrap_or_clone(self.0.remove(i).1))
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&String, &J)> + Clone {
        self.0.iter().map(|(k, v)| (&**k, &**v))
    }
    pub fn iter_held(&self) -> impl Iterator<Item = (&String, &Arc<J>)> {
        self.0.iter().map(|(k, v)| (&**k, v))
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &String> + Clone {
        self.0.iter().map(|(k, _)| &**k)
    }
    /// Every space, to be changed: none is shared any more.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&String, &mut J)> {
        self.0.iter_mut().map(|(k, v)| (&**k, Arc::make_mut(v)))
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut J> {
        self.0.iter_mut().map(|(_, v)| Arc::make_mut(v))
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &J> + Clone {
        self.0.iter().map(|(_, v)| &**v)
    }
    pub fn to_map(&self) -> Map<String, J> {
        self.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }
}
/// The same spaces; their order says nothing.
impl PartialEq for Spaces {
    fn eq(&self, other: &Spaces) -> bool {
        self.len() == other.len() && self.0.iter().all(|(k, v)| other.held(k).is_some_and(|o| Arc::ptr_eq(v, o) || v == o))
    }
}
impl Index<&str> for Spaces {
    type Output = J;
    fn index(&self, name: &str) -> &J {
        self.get(name).unwrap_or(&J::Null)
    }
}
impl IndexMut<&str> for Spaces {
    fn index_mut(&mut self, name: &str) -> &mut J {
        if !self.contains_key(name) {
            self.insert(name.to_string(), J::Null);
        }
        self.get_mut(name).expect("just put there")
    }
}
impl FromIterator<(String, J)> for Spaces {
    fn from_iter<T: IntoIterator<Item = (String, J)>>(all: T) -> Spaces {
        let mut s = Spaces::new();
        all.into_iter().for_each(|(k, v)| { s.insert(k, v); });
        s
    }
}
impl<'a> IntoIterator for &'a Spaces {
    type Item = (&'a String, &'a J);
    type IntoIter = std::iter::Map<std::slice::Iter<'a, (Arc<String>, Arc<J>)>, fn(&'a (Arc<String>, Arc<J>)) -> (&'a String, &'a J)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(k, v)| (&**k, &**v))
    }
}
