// Ulid based id macros

/// Define new ULID based id type that implements Display, From<Ulid>, and Deref<Target=Ulid>.
#[macro_export]
macro_rules! ulid_id {
    ($type_name:ident) => {
        /// A wrapped [`ulid::Ulid`] based id. See the [`ulid_id`] macro.
        #[derive(
            PartialOrd,
            Ord,
            PartialEq,
            Eq,
            Hash,
            Clone,
            Copy,
            serde::Serialize,
            serde::Deserialize,
            redb_derive::RedbUlidId,
        )]
        pub struct $type_name(ulid::Ulid);

        impl $type_name {
            pub fn new() -> Self {
                Self(ulid::Ulid::new())
            }

            pub fn from_datetime(date_time: chrono::DateTime<chrono::Utc>) -> Self {
                Self(ulid::Ulid::from_datetime(date_time.into()))
            }

            pub fn min() -> Self {
                Self(ulid::Ulid(u128::MIN))
            }

            pub fn max() -> Self {
                Self(ulid::Ulid(u128::MAX))
            }
        }

        impl std::fmt::Display for $type_name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0.to_string())
            }
        }

        impl core::fmt::Debug for $type_name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0.to_string())
            }
        }

        impl From<ulid::Ulid> for $type_name {
            fn from(ulid: ulid::Ulid) -> Self {
                $type_name(ulid)
            }
        }

        impl std::ops::Deref for $type_name {
            type Target = ulid::Ulid;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    };
}
