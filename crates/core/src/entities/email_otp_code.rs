use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// One-time email verification code record (only HMAC hash stored, never plaintext).
#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "email_otp_codes")]
pub struct Model {
  #[sea_orm(primary_key)]
  pub id: i64,
  pub email: String,
  /// `"login"` or `"bind"` (domain-separated to prevent cross-flow replay).
  pub purpose: String,
  /// Set when `purpose == "bind"` to pin the OTP to the initiating authenticated user.
  pub user_id: Option<i32>,
  pub code_hash: String,
  pub attempts: i32,
  pub ip_hash: String,
  pub created_at: DateTimeWithTimeZone,
  pub expires_at: DateTimeWithTimeZone,
  pub consumed_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
  #[sea_orm(
    belongs_to = "super::user::Entity",
    from = "Column::UserId",
    to = "super::user::Column::Id"
  )]
  User,
}

impl Related<super::user::Entity> for Entity {
  fn to() -> RelationDef {
    Relation::User.def()
  }
}

impl ActiveModelBehavior for ActiveModel {}
