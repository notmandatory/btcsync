use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, parse_macro_input};

/// For an existing serializable type, implement REDB Value trait.
#[proc_macro_derive(RedbSerdeValue)]
pub fn derive_redb_serde_value(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;

    // Generate the implementation
    let expanded = quote! {
        impl redb::Value for #name {
            type SelfType<'a> = #name;
            type AsBytes<'a> = Vec<u8>;

            fn fixed_width() -> Option<usize> {
                None
            }

            fn from_bytes<'a>(value_bytes: &'a [u8]) -> Self::SelfType<'a>
            where
                Self: 'a,
            {
                ciborium::from_reader(value_bytes).expect("Failed to deserialize value")
            }

            fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
            where
                Self: 'b,
            {
                let mut serialized = Vec::<u8>::new();
                ciborium::into_writer(value, &mut serialized).expect("Failed to serialize value");
                serialized
            }

            fn type_name() -> redb::TypeName {
                redb::TypeName::new(stringify!(#name))
            }
        }
    };

    // Return the generated code
    TokenStream::from(expanded)
}

/// For an existing serializable type, implement REDB Key trait.
///
/// Type must also implement Ord.
#[proc_macro_derive(RedbSerdeKey)]
pub fn derive_redb_serde_key(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;

    // Generate the implementation
    let expanded = quote! {
        impl redb::Key for #name {
            fn compare(value_bytes_1: &[u8], value_bytes_2: &[u8]) -> std::cmp::Ordering {
                let value_1: #name = ciborium::from_reader(value_bytes_1).unwrap();
                let value_2: #name = ciborium::from_reader(value_bytes_2).unwrap();
                value_1.cmp(&value_2)
            }
        }
    };

    // Return the generated code
    TokenStream::from(expanded)
}

/// For an existing ULID id type, implement REDB Value and Key traits.
#[proc_macro_derive(RedbUlidId)]
pub fn derive_redb_ulid_id_value(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;

    // TODO enforce that the type is of the form: `struct NameId(Ulid);`

    // Generate the implementation
    let expanded = quote! {
        impl redb::Value for #name {
            type SelfType<'a> = #name;
            type AsBytes<'a> = [u8; 16];

            fn fixed_width() -> Option<usize> {
                Some(16)
            }

            fn from_bytes<'a>(serialized_ulid: &'a [u8]) -> Self::SelfType<'a>
            where
                Self: 'a,
            {
                debug_assert_eq!(serialized_ulid.len(), 16);
                let serialized_ulid: Self::AsBytes<'a> = serialized_ulid[0..16].try_into().unwrap();
                let ulid = ulid::Ulid::from_bytes(serialized_ulid);
                #name(ulid)
            }

            fn as_bytes<'a, 'b: 'a>(ulid_key: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
            where
                Self: 'b,
            {
                ulid_key.0.to_bytes()
            }

            fn type_name() -> redb::TypeName {
                redb::TypeName::new(stringify!(#name))
            }
        }

        impl redb::Key for #name {
            fn compare(ulid_bytes_1: &[u8], ulid_bytes_2: &[u8]) -> std::cmp::Ordering {
                let ulid1 = ulid::Ulid::from_bytes(ulid_bytes_1[0..16].try_into().unwrap());
                let ulid2 = ulid::Ulid::from_bytes(ulid_bytes_2[0..16].try_into().unwrap());
                ulid1.cmp(&ulid2)
            }
        }
    };

    // Return the generated code
    TokenStream::from(expanded)
}

#[proc_macro_derive(DisplayEnum)]
pub fn display_enum(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;

    let output = match input.data {
        Data::Enum(ref data_enum) => {
            let variants = &data_enum.variants;
            let variant_names: Vec<_> = variants.iter().map(|v| &v.ident).collect();

            quote! {
                impl std::fmt::Display for #name {
                    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        match self {
                            #(#name::#variant_names => write!(f, stringify!(#variant_names)),)*
                        }
                    }
                }
            }
        }
        _ => panic!("DisplayEnum can only be derived for enums"),
    };

    output.into()
}
