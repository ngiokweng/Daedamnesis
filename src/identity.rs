//! Domain-specific UUID identities with the same portable serialized representation.

macro_rules! identity {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(
            Debug,
            Clone,
            Copy,
            Default,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(uuid::Uuid);

        impl $name {
            /// Creates a randomly generated identity in this domain.
            pub fn new_v4() -> Self {
                Self(uuid::Uuid::new_v4())
            }

            /// Parses a UUID string into this domain's identity.
            pub fn parse_str(value: &str) -> Result<Self, uuid::Error> {
                uuid::Uuid::parse_str(value).map(Self)
            }

            /// Returns the all-zero identity.
            pub const fn nil() -> Self {
                Self(uuid::Uuid::nil())
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(formatter)
            }
        }

        impl std::str::FromStr for $name {
            type Err = uuid::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse_str(value)
            }
        }

        impl From<uuid::Uuid> for $name {
            fn from(value: uuid::Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for uuid::Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

identity!(ExperienceId, "Stable identity of an admitted Experience.");
identity!(
    BundleId,
    "Stable identity shared by all versions of a Bundle."
);
identity!(
    FeedbackId,
    "Stable identity of a contextual Feedback report."
);
identity!(
    RetrievalTraceId,
    "Stable identity of one retrieval decision."
);
identity!(
    RevisionId,
    "Stable identity of a meaningful revision and its optional pre-change snapshot."
);
identity!(
    ConflictId,
    "Stable identity of an explicit Experience disagreement."
);

identity!(
    ReportId,
    "Stable identity of one declared Experience application."
);
identity!(
    ApplicationSnapshotId,
    "Stable identity of retained application content evidence."
);
identity!(
    StatisticsGroupId,
    "Identity of an Experience application statistics group."
);
