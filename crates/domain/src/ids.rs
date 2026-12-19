use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            pub fn from_uuid(id: Uuid) -> Self {
                Self(id)
            }

            pub fn as_uuid(self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

id_type!(UserId);
id_type!(OrganisationId);
id_type!(ProjectId);
id_type!(ApiKeyId);
id_type!(TraceId);
id_type!(SpanId);
id_type!(DatasetId);
id_type!(DatasetVersionId);
id_type!(DatasetItemId);
id_type!(PromptId);
id_type!(PromptVersionId);
id_type!(EvaluationRunId);
id_type!(EvaluationResultId);
id_type!(ExperimentId);
id_type!(JobId);
id_type!(AlertRuleId);
id_type!(AlertEventId);
