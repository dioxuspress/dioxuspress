//! accounts 层页面（`accounts` feature，docs/FEATURE_TIERS.md）：论坛、我的话题、
//! 管理后台。未编译时由 `absent_pages!` 生成同名 404 组件，`Route` 不变。

use dioxus::prelude::*;

use crate::components::module_gate::ModuleGate;
use module_admin::admin::{
  AdminCommentsPage, AdminDashboardPage, AdminModerationPage, AdminModerationSettingsPage,
  AdminTopicsPage, AdminUsersPage,
};
use module_forum::forum::{
  MyTopicsPage, NewTopicPage, TopicDetailPage, TopicsByTagPage, TopicsIndexPage,
};

#[component]
pub fn TopicsIndex() -> Element {
  rsx! { ModuleGate { id: "forum".to_string(), TopicsIndexPage {} } }
}

#[component]
pub fn TopicsNew() -> Element {
  rsx! { ModuleGate { id: "forum".to_string(), NewTopicPage {} } }
}

#[component]
pub fn TopicsByTag(tag: String) -> Element {
  rsx! { ModuleGate { id: "forum".to_string(), TopicsByTagPage { tag } } }
}

#[component]
pub fn TopicDetail(id: i32) -> Element {
  rsx! { ModuleGate { id: "forum".to_string(), TopicDetailPage { id } } }
}

#[component]
pub fn MyTopics() -> Element {
  rsx! { ModuleGate { id: "forum".to_string(), MyTopicsPage {} } }
}

#[component]
pub fn AccountSettings() -> Element {
  rsx! { crate::components::account_settings::AccountSettingsPage {} }
}

fn admin_commerce_panel() -> Element {
  #[cfg(feature = "course")]
  {
    rsx! { crate::components::admin_commerce::AdminCommercePanel {} }
  }
  #[cfg(not(feature = "course"))]
  {
    rsx! {}
  }
}

/// 可组合的后台概览页外壳：默认包含核心统计 +（`course` 开启时）付费与会员摘要，
/// 宿主站点（如 `rustineverything-pro`）可通过 `children` 追加业务专属看板。
#[component]
pub fn AdminDashboardView(#[props(default)] children: Element) -> Element {
  rsx! {
      AdminDashboardPage {
          {admin_commerce_panel()}
          {children}
      }
  }
}

#[component]
pub fn AdminDashboard() -> Element {
  rsx! { AdminDashboardView {} }
}

#[component]
pub fn AdminUsers() -> Element {
  rsx! { AdminUsersPage {} }
}

#[component]
pub fn AdminComments() -> Element {
  rsx! { AdminCommentsPage {} }
}

#[component]
pub fn AdminTopics() -> Element {
  rsx! { AdminTopicsPage {} }
}

#[component]
pub fn AdminModeration() -> Element {
  rsx! { AdminModerationPage {} }
}

#[component]
pub fn AdminModerationSettings() -> Element {
  rsx! { AdminModerationSettingsPage {} }
}
