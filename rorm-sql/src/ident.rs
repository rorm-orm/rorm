use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;
use std::hash::Hasher;
use std::ops::Deref;
use std::sync::Arc;

pub enum Ident {
    Static(&'static str),
    Owned(String),
    Boxed(Box<str>),
    Arced(Arc<str>),
}

impl Clone for Ident {
    fn clone(&self) -> Self {
        match self {
            Ident::Static(x) => Ident::Static(x),
            Ident::Owned(x) => Ident::Arced(Arc::from(x.as_str())),
            Ident::Boxed(x) => Ident::Arced(Arc::from(x.as_ref())),
            Ident::Arced(x) => Ident::Arced(x.clone()),
        }
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        <str as fmt::Display>::fmt(self, f)
    }
}

impl fmt::Debug for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        <str as fmt::Debug>::fmt(self, f)
    }
}

impl Deref for Ident {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        match self {
            Ident::Static(x) => x,
            Ident::Owned(x) => x,
            Ident::Boxed(x) => x,
            Ident::Arced(x) => x,
        }
    }
}

impl Ord for Ident {
    fn cmp(&self, other: &Self) -> Ordering {
        <str as Ord>::cmp(self, other)
    }
}

impl PartialOrd for Ident {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        <str as PartialOrd>::partial_cmp(self, other)
    }
}

impl PartialOrd<str> for Ident {
    fn partial_cmp(&self, other: &str) -> Option<Ordering> {
        <str as PartialOrd>::partial_cmp(self, other)
    }
}

impl Eq for Ident {}

impl PartialEq for Ident {
    fn eq(&self, other: &Self) -> bool {
        <str as PartialEq>::eq(&*self, &*other)
    }
}

impl PartialEq<str> for Ident {
    fn eq(&self, other: &str) -> bool {
        <str as PartialEq>::eq(self, other)
    }
}

impl Hash for Ident {
    fn hash<H: Hasher>(&self, state: &mut H) {
        str::hash(self, state)
    }
}

impl From<&'static str> for Ident {
    fn from(value: &'static str) -> Self {
        Self::Static(value)
    }
}

impl From<String> for Ident {
    fn from(value: String) -> Self {
        Self::Owned(value)
    }
}

impl From<Box<str>> for Ident {
    fn from(value: Box<str>) -> Self {
        Self::Boxed(value)
    }
}

impl From<Arc<str>> for Ident {
    fn from(value: Arc<str>) -> Self {
        Self::Arced(value)
    }
}

#[cfg(test)]
mod tests {
    use crate::ident::Ident;

    #[test]
    fn ident_size() {
        assert_eq!(size_of::<Ident>(), 24);
        assert_eq!(align_of::<Ident>(), 8);
    }
}
