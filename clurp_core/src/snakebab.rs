use std::hash::{Hash, Hasher};

/// snake_case and kebab-case -> snake-kebab -> snakebab
/// A wrapper around &str that treats '-' and '_' as equivalent for equality and hashing.
/// This is used for command and parameter names in clurp, so that users can use either
#[derive(Copy, Clone, Debug)]
pub(crate) struct Snakebab<'a>(&'a str);

impl<'a> Snakebab<'a> {
    fn new(s: &'a str) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for Snakebab<'a> {
    fn from(value: &'a str) -> Self {
        Self::new(value)
    }
}

impl<'a, 'b> PartialEq<Snakebab<'b>> for Snakebab<'a> {
    fn eq(&self, other: &Snakebab<'b>) -> bool {
        // Compare char-by-char in normalized space, no allocation needed.
        let a = self.0.chars().map(|c| if c == '-' { '_' } else { c });
        let b = other.0.chars().map(|c| if c == '-' { '_' } else { c });
        a.eq(b)
    }
}

impl<'a> Eq for Snakebab<'a> {}

impl<'a> Hash for Snakebab<'a> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Must hash exactly the same normalized representation used by Eq.
        for ch in self.0.chars().map(|c| if c == '-' { '_' } else { c }) {
            ch.hash(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Snakebab;
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};

    #[test]
    fn from_str_into_works() {
        let key: Snakebab<'_> = "asdf".into();
        assert_eq!(key, Snakebab::new("asdf"));
    }

    #[test]
    fn eq_treats_dash_and_underscore_as_equal() {
        assert_eq!(Snakebab::new("foo_bar"), Snakebab::new("foo-bar"));
        assert_eq!(Snakebab::new("a-b-c"), Snakebab::new("a_b_c"));
        assert_ne!(Snakebab::new("foo_bar"), Snakebab::new("fooXbar"));
    }

    #[test]
    fn hash_is_consistent_with_eq() {
        fn hash_of(v: Snakebab<'_>) -> u64 {
            let mut h = DefaultHasher::new();
            v.hash(&mut h);
            h.finish()
        }

        assert_eq!(
            hash_of(Snakebab::new("foo_bar")),
            hash_of(Snakebab::new("foo-bar"))
        );
    }

    #[test]
    fn hashmap_lookup_works_with_dash_or_underscore() {
        let mut map: HashMap<Snakebab<'_>, i32> = HashMap::new();
        map.insert(Snakebab::new("foo_bar"), 42);

        assert_eq!(map.get(&Snakebab::new("foo-bar")), Some(&42));
        assert_eq!(map.get(&Snakebab::new("foo_bar")), Some(&42));
    }
}
