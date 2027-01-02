use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::engines::module::ModuleSettings;
use crate::i18n::Language;

/// 默认站点名（未配置或为空时的回退）。
pub const DEFAULT_SITE_NAME: &str = "DioxusPress";
/// 默认布局名（Phase 3.3）。
pub const DEFAULT_LAYOUT: &str = "classic";
/// 默认主题 id。
pub const DEFAULT_THEME: &str = "ocean";
/// 默认站点图标路径（对应 `assets/images/favicon.ico`）。
pub const DEFAULT_FAVICON: &str = "/images/favicon.ico";
/// 默认社交分享图路径（对应 `assets/images/og-default.jpg`）。
pub const DEFAULT_OG_IMAGE: &str = "/images/og-default.jpg";
/// 默认工信部备案查询链接。
pub const DEFAULT_ICP_URL: &str = "https://beian.miit.gov.cn/";

fn default_site_name() -> String {
  DEFAULT_SITE_NAME.to_string()
}

fn default_layout() -> String {
  DEFAULT_LAYOUT.to_string()
}

fn default_theme() -> String {
  DEFAULT_THEME.to_string()
}

fn default_language() -> String {
  "zh".to_string()
}

fn default_favicon() -> String {
  DEFAULT_FAVICON.to_string()
}

fn default_og_image() -> String {
  DEFAULT_OG_IMAGE.to_string()
}

fn default_true() -> bool {
  true
}

fn default_billing_mode() -> String {
  "one_time".to_string()
}

fn default_currency() -> String {
  "CNY".to_string()
}

fn non_empty_str(opt: Option<&str>) -> Option<&str> {
  opt.map(str::trim).filter(|s| !s.is_empty())
}

/// 官方 `site.json` JSON Schema 在线地址（用于 IDE 自动补全与字段校验）。
pub const SITE_SCHEMA_URL: &str = "https://dioxuspress.dev/schemas/site.schema.json";

/// DioxusPress 站点级非敏感配置文件（`assets/site.json`）根结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SiteConfig {
  /// 站点名称（用于浏览器标题后缀、顶栏纯文字站名与页脚默认版权主体；留空回退 `"DioxusPress"`）。
  #[serde(default = "default_site_name")]
  pub site_name: String,
  /// 站点一句话描述（注入首页默认 `<meta name="description">` 与 RSS `<description>`）。
  #[serde(default)]
  pub site_description: String,
  /// 默认主题 id（见 [`crate::engines::theme::THEMES`]）；访客可用 cookie 覆盖。
  #[serde(default = "default_theme")]
  pub theme: String,
  /// 顶栏主题切换器允许开放的主题 id 白名单（留空默认展示全部内置主题；仅配单个主题如 `["ocean"]` 时自动隐藏切换器）。
  #[serde(default)]
  pub available_themes: Vec<String>,
  /// 当前生效布局：`"classic"`（默认门户）、`"docs"`（类 Docusaurus 文档站）或 `"minimal"`（极简阅读条）。
  #[serde(default = "default_layout")]
  pub active_layout: String,
  /// 默认界面语言：`"zh"`（默认）或 `"en"`。无 `?lang=` 与 `site_lang` cookie 时生效。
  #[serde(default = "default_language")]
  pub default_language: String,
  /// 站点默认作者署名（如 `"yuxuetr"`）。
  #[serde(default)]
  pub author: String,
  /// 站点图标路径（如 `"/images/favicon.ico"` 或 `"/images/favicon.svg"`）。
  #[serde(default = "default_favicon")]
  pub favicon: String,
  /// 16×16 PNG 浏览器图标路径（可选，如 `"/images/favicon-16.png"`）。
  #[serde(default)]
  pub favicon_16: Option<String>,
  /// 32×32 PNG 浏览器图标路径（可选，如 `"/images/favicon-32.png"`）。
  #[serde(default)]
  pub favicon_32: Option<String>,
  /// iOS 主屏图标路径（可选，如 `"/images/apple-touch-icon.png"`）。
  #[serde(default)]
  pub apple_touch_icon: Option<String>,
  /// Web App Manifest 路径（可选，如 `"/images/site.webmanifest"`）。
  #[serde(default)]
  pub manifest: Option<String>,
  /// 顶栏浅色/默认 Logo 图片路径（可选，如 `"/images/logo-light.png"`；留空则仅显示文字站名）。
  #[serde(default)]
  pub logo: Option<String>,
  /// 顶栏深色模式 Logo 图片路径（可选，如 `"/images/logo-dark.png"`；未配置时复用 `logo`）。
  #[serde(default)]
  pub logo_dark: Option<String>,
  /// 紧凑顶栏 / 窄屏独立品牌图标路径（可选，如 `"/images/logo-mobile.png"`）。
  #[serde(default)]
  pub logo_mobile: Option<String>,
  /// `logo` / `logo_dark` 是否已内含站名文字（为 `true` 时横版 Logo 旁不再重复渲染文字站名）。
  #[serde(default)]
  pub logo_wordmark: bool,
  /// 默认 Open Graph / Twitter 分享图路径（默认 `"/images/og-default.jpg"`）。
  #[serde(default = "default_og_image")]
  pub og_image: String,
  /// 可选 X / Twitter 账号（如 `"@yuxuetr"`），非空时注入 `<meta name="twitter:site">`。
  #[serde(default)]
  pub twitter_handle: Option<String>,
  /// 案例页「提交案例」按钮外链（留空则隐藏提交按钮）。
  #[serde(default)]
  pub submit_case_url: Option<String>,
  /// 文档页底部「在 GitHub 上编辑此页」链接前缀（如 `"https://github.com/org/repo/edit/main/assets/docs"`）。
  #[serde(default)]
  pub docs_edit_url_base: Option<String>,
  /// 顶部可关闭公告条配置（留空时不展示）。
  #[serde(default)]
  pub announcement: Option<AnnouncementSettings>,
  /// 首页 Hero 区域自定义文案（留空时回退到 `assets/i18n/{zh,en}.ftl` 的 `hero.*`）。
  #[serde(default)]
  pub hero: HeroSettings,
  /// 开源项目首页（`active_layout = "docs"`）特性展示卡片列表。
  #[serde(default)]
  pub features: Vec<FeatureItem>,
  /// 页脚口号、版权、ICP 备案号与外部社交链接。
  #[serde(default)]
  pub footer: FooterSettings,
  /// 播客页面配置（外部平台订阅链接等）。
  #[serde(default)]
  pub podcast: PodcastSettings,
  /// 段落标注（Annotation）按资源类型的启用开关。
  #[serde(default)]
  pub annotations: AnnotationsSettings,
  /// 额外自定义顶栏导航项（在 `docs` 布局顶栏与移动抽屉追加站内或外部链接，如 `[{"key": "nav.templates", "route": "/templates"}]`）。
  #[serde(default)]
  pub navigation: Vec<NavItem>,
  /// OAuth 第三方授权登录配置（需 `accounts` 特性档位与对应环境变量凭据）。
  #[serde(default)]
  pub auth: AuthSettings,
  /// 模块开关：key = ModuleSpec.id，value = `{ enabled: true|false }`。
  /// `ModuleEngine::init` 读取该字段覆盖默认 enabled 状态。
  #[serde(default)]
  pub modules: BTreeMap<String, ModuleSettings>,
  /// Phase 4.3：审核配置（独立于通用 `modules` 开关，因为还有 LLM 开关、
  /// 阈值与链接黑名单）。
  /// 默认 disabled → 整条流水线为空，提交直接通过，不调 LLM。
  /// 由 `crates/modules/moderation::ModerationPipeline::from_site_config`
  /// 读取并装载。
  #[serde(default)]
  pub moderation: ModerationSettings,
  /// M6 会员自助购买配置（默认关闭，支持预付时长卡与 Creem 周期订阅）。
  #[serde(default)]
  pub membership: MembershipSettings,
}

/// 顶部可关闭公告条配置（常用于版本发布或活动提示）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AnnouncementSettings {
  /// 公告唯一标识（访客关闭后以 `dp_ann_{id}` 写入 `localStorage`；变更 `id` 会重新展示）。
  #[serde(default)]
  pub id: String,
  /// 公告正文（中文或单语默认文本；为空时不渲染公告条）。
  #[serde(default)]
  pub text: String,
  /// 公告正文英文覆盖（可选；未配置时回退到 `text`）。
  #[serde(default)]
  pub text_en: Option<String>,
  /// 点击公告条跳转链接（支持站内路由如 `"/docs/guide"` 或外部 URL）。
  #[serde(default)]
  pub href: Option<String>,
}

impl AnnouncementSettings {
  /// 按语言取非空公告文案（英文未配置时回退中文）。
  pub fn text_for(&self, lang: Language) -> Option<&str> {
    match lang {
      Language::En => {
        non_empty_str(self.text_en.as_deref()).or_else(|| non_empty_str(Some(&self.text)))
      }
      Language::Zh => non_empty_str(Some(&self.text)),
    }
  }

  /// 可选跳转链接。
  pub fn href_or_none(&self) -> Option<&str> {
    non_empty_str(self.href.as_deref())
  }

  /// `localStorage` 持久化键名。
  pub fn storage_key(&self) -> String {
    let suffix = non_empty_str(Some(&self.id)).unwrap_or("default");
    format!("dp_ann_{suffix}")
  }
}

/// 首页 Hero 区域自定义文案（留空时回退到 `i18n` 的 `hero.title` / `hero.subtitle`）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct HeroSettings {
  /// 首页主标题上方的胶囊徽章文案（中文）。
  #[serde(default)]
  pub badge: Option<String>,
  /// 首页主标题上方的胶囊徽章文案（英文覆盖）。
  #[serde(default)]
  pub badge_en: Option<String>,
  /// 首页 Hero 主标题（中文）。
  #[serde(default)]
  pub title: Option<String>,
  /// 首页 Hero 主标题（英文覆盖）。
  #[serde(default)]
  pub title_en: Option<String>,
  /// 首页 Hero 副标题描述（中文）。
  #[serde(default)]
  pub subtitle: Option<String>,
  /// 首页 Hero 副标题描述（英文覆盖）。
  #[serde(default)]
  pub subtitle_en: Option<String>,
  /// 开源项目首页一键复制终端命令（如 `"git clone ..."` 或 `"cargo add ..."`）。
  #[serde(default)]
  pub install_command: Option<String>,
  /// 主行动按钮文案（中文）。
  #[serde(default)]
  pub primary_cta_text: Option<String>,
  /// 主行动按钮文案（英文覆盖）。
  #[serde(default)]
  pub primary_cta_text_en: Option<String>,
  /// 主行动按钮跳转路径或 URL（留空时不展示主按钮）。
  #[serde(default)]
  pub primary_cta_href: Option<String>,
  /// 次行动按钮文案（中文）。
  #[serde(default)]
  pub secondary_cta_text: Option<String>,
  /// 次行动按钮文案（英文覆盖）。
  #[serde(default)]
  pub secondary_cta_text_en: Option<String>,
  /// 次行动按钮跳转路径或 URL（留空时不展示次按钮）。
  #[serde(default)]
  pub secondary_cta_href: Option<String>,
}

/// 开源项目首页特性卡片（`active_layout = "docs"` 时渲染为 3 列栅格）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct FeatureItem {
  /// 图标标识（支持内置 `"bolt"` / `"book"` / `"layers"` / `"search"` / `"shield"` / `"palette"` 或短字符）。
  #[serde(default)]
  pub icon: String,
  /// 特性标题（中文或默认语言）。
  pub title: String,
  /// 特性标题（英文覆盖）。
  #[serde(default)]
  pub title_en: Option<String>,
  /// 特性详细说明（中文或默认语言）。
  #[serde(default)]
  pub description: String,
  /// 特性详细说明（英文覆盖）。
  #[serde(default)]
  pub description_en: Option<String>,
  /// 点击卡片跳转的目标路由或外链（可选）。
  #[serde(default)]
  pub href: Option<String>,
}

impl FeatureItem {
  pub fn title_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.title_en.as_deref()).unwrap_or(&self.title),
      Language::Zh => &self.title,
    }
  }

  pub fn description_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.description_en.as_deref()).unwrap_or(&self.description),
      Language::Zh => &self.description,
    }
  }

  pub fn href_or_none(&self) -> Option<&str> {
    non_empty_str(self.href.as_deref())
  }
}

/// 页脚自定义信息（口号、版权、备案号、客服邮箱、法务链接、社交链接、多列分组）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct FooterSettings {
  /// 页脚口号（中文）；未配置时回退到 `i18n` 的 `footer.tagline`。
  #[serde(default)]
  pub tagline: Option<String>,
  /// 页脚口号（英文）；未配置时回退到 `i18n` 的 `footer.tagline`。
  #[serde(default)]
  pub tagline_en: Option<String>,
  /// 版权声明文本（如 `"2024–2026 Rust in Everything"`）；未配置时回退到 `site_name`。
  #[serde(default)]
  pub copyright: Option<String>,
  /// ICP 备案号（如 `"京ICP备xxxxxxxx号"`）；为空时不渲染备案链接。
  #[serde(default)]
  pub icp: Option<String>,
  /// 备案跳转链接（默认 `"https://beian.miit.gov.cn/"`）。
  #[serde(default)]
  pub icp_url: Option<String>,
  /// 可选客服与合规联系邮箱（如 `"support@example.com"`）；非空时在页脚展示 `mailto:` 链接。
  #[serde(default)]
  pub support_email: Option<String>,
  /// 可选页脚法务与商业合规链接（如 `/pricing`、`/terms`、`/privacy`）；留空时不渲染。
  #[serde(default)]
  pub legal_links: Vec<FooterLink>,
  /// 页脚「社区」栏展示的外部社交链接（GitHub / X / Discord 等）。
  #[serde(default)]
  pub social: Vec<SocialLink>,
  /// 类 Docusaurus 多列页脚链接分组（非空时在 `DocsShell` 中优先渲染）。
  #[serde(default)]
  pub columns: Vec<FooterColumn>,
}

impl FooterSettings {
  /// 返回过滤掉空文案或非法 URL 后的有效页脚法务/合规链接。
  pub fn valid_legal_links(&self) -> Vec<&FooterLink> {
    self
      .legal_links
      .iter()
      .filter(|lnk| non_empty_str(Some(lnk.label.as_str())).is_some() && lnk.safe_href().is_some())
      .collect()
  }
}

/// 多列结构化页脚单列配置。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct FooterColumn {
  /// 列分组标题（中文或默认语言）。
  pub title: String,
  /// 列分组标题（英文覆盖）。
  #[serde(default)]
  pub title_en: Option<String>,
  /// 该列包含的导航或外部链接列表。
  #[serde(default)]
  pub links: Vec<FooterLink>,
}

impl FooterColumn {
  pub fn title_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.title_en.as_deref()).unwrap_or(&self.title),
      Language::Zh => &self.title,
    }
  }
}

/// 多列页脚中的单条内外链。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct FooterLink {
  /// 链接显示名称（中文或默认语言）。
  pub label: String,
  /// 链接显示名称（英文覆盖）。
  #[serde(default)]
  pub label_en: Option<String>,
  /// 跳转目标（以 `"/"` 开头走 SPA 站内路由，以 `"http"` 开头作为新标签外链打开）。
  pub href: String,
}

impl FooterLink {
  pub fn label_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.label_en.as_deref()).unwrap_or(&self.label),
      Language::Zh => &self.label,
    }
  }

  /// 校验并返回安全的跳转目标：允许站内相对路径（以单 `/` 开头）、`https://`、`http://` 或 `mailto:`。
  pub fn safe_href(&self) -> Option<&str> {
    let trimmed = self.href.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
      return None;
    }
    if let Some(rest) = trimmed.strip_prefix('/') {
      if rest.starts_with('/') {
        return None;
      }
      return Some(trimmed);
    }
    if let Some(rest) = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://"))
    {
      let host = rest.split(['/', '?', '#']).next().unwrap_or("");
      if host.is_empty() || host.starts_with('.') || host.ends_with('.') || !host.contains('.') {
        return None;
      }
      return Some(trimmed);
    }
    if let Some(addr) = trimmed.strip_prefix("mailto:") {
      let email = addr.split('?').next().unwrap_or("");
      if is_valid_support_email(email) {
        return Some(trimmed);
      }
    }
    None
  }
}

fn is_valid_support_email(raw: &str) -> bool {
  let trimmed = raw.trim();
  if trimmed.is_empty()
    || trimmed.len() > 254
    || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
  {
    return false;
  }
  let Some((local, domain)) = trimmed.split_once('@') else {
    return false;
  };
  !local.is_empty()
    && !domain.is_empty()
    && !domain.contains('@')
    && !domain.starts_with('.')
    && !domain.ends_with('.')
    && domain.contains('.')
}

/// 页脚外部社交或社区链接。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SocialLink {
  /// 平台名称（如 `"GitHub"`、`"Discord"`；包含 `"GitHub"` 时会自动提取为文档顶栏仓库图标链接）。
  pub label: String,
  /// 完整外部链接地址。
  pub url: String,
}

/// 播客页面配置（Apple Podcasts、Spotify、小宇宙等外部订阅入口）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PodcastSettings {
  /// 外部播客平台订阅链接列表（按顺序展示在 `/podcast` 订阅栏，并同步注入 Schema.org `sameAs`）。
  #[serde(default)]
  pub platforms: Vec<PodcastPlatformLink>,
}

impl PodcastSettings {
  /// 返回过滤掉空文案或非法 URL 后的有效外部订阅平台列表。
  pub fn valid_platforms(&self) -> Vec<&PodcastPlatformLink> {
    self
      .platforms
      .iter()
      .filter(|p| non_empty_str(Some(p.label.as_str())).is_some() && p.safe_url().is_some())
      .collect()
  }
}

/// 单个外部播客平台订阅入口。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PodcastPlatformLink {
  /// 平台展示名称（中文或默认语言，如 `"Apple Podcasts"`、`"小宇宙"`）。
  pub label: String,
  /// 平台展示名称英文覆盖（可选；未配置时复用 `label`）。
  #[serde(default)]
  pub label_en: Option<String>,
  /// 外部平台订阅链接（仅允许安全的 `https://` 地址）。
  pub url: String,
}

impl PodcastPlatformLink {
  /// 按界面语言返回平台展示名称（英文未配置时回退默认名称）。
  pub fn label_for(&self, lang: Language) -> &str {
    let fallback = non_empty_str(Some(self.label.as_str())).unwrap_or("");
    match lang {
      Language::En => non_empty_str(self.label_en.as_deref()).unwrap_or(fallback),
      Language::Zh => fallback,
    }
  }

  /// 校验并返回安全的 `https://` 订阅链接（拒绝非 HTTPS、含空白/控制字符或缺少域名的地址）。
  pub fn safe_url(&self) -> Option<&str> {
    let trimmed = self.url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
      return None;
    }
    let rest = trimmed.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || !host.contains('.') {
      return None;
    }
    Some(trimmed)
  }
}

/// 段落标注（Annotation）按资源类型的启用开关（需 `accounts` 特性档位）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AnnotationsSettings {
  /// 是否在课程章节页开启段落划线标注（默认 `true`）。
  #[serde(default = "default_true")]
  pub course: bool,
  /// 是否在文档详情页开启段落划线标注（默认 `true`）。
  #[serde(default = "default_true")]
  pub doc: bool,
  /// 是否在博客文章页开启段落划线标注（默认 `false`）。
  #[serde(default)]
  pub blog: bool,
}

impl Default for AnnotationsSettings {
  fn default() -> Self {
    Self { course: true, doc: true, blog: false }
  }
}

impl AnnotationsSettings {
  /// 判断指定资源类型是否启用段落标注。
  pub fn is_enabled(&self, kind: &str) -> bool {
    match kind {
      "course" => self.course,
      "doc" => self.doc,
      "blog" => self.blog,
      _ => false,
    }
  }
}

/// 审核功能在 site.json 中的配置块。**默认 disabled**，意味着评论 / 话题 /
/// 标注的提交路径不会调用任何 LLM。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ModerationSettings {
  /// 总开关。默认 `false`。
  #[serde(default)]
  pub enabled: bool,
  /// 是否让 LLM 审核（内置 stage，见 `module_moderation::LlmModerationStage`）。
  /// 还需配置 LLM 环境变量（`OPENAI_LLM_*` / `ANTHROPIC_LLM_*`），未配置时跳过。
  #[serde(default)]
  pub llm_review: bool,
  /// LLM 调用失败 / 回复无法解析时怎么处理这条提交。默认送人工复核。
  #[serde(default)]
  pub on_llm_failure: LlmFailureAction,
  /// 可选：覆盖默认阈值（block_above = 0.9 / flag_above = 0.5）。
  /// 留空表示用默认。
  #[serde(default)]
  pub thresholds: Option<ModerationThresholdsConfig>,
  /// URL 域名黑名单。命中即 Block（score=1.0），不走 LLM。
  /// 匹配规则（不区分大小写）：
  /// - 精确：`"scam.com"` 只匹配 host = `scam.com`
  /// - 通配：`"*.phishing.example"` 匹配 `sub.phishing.example` 与
  ///   `phishing.example` 本身
  ///
  /// 默认空 → 该 stage 不注册，零开销。
  #[serde(default)]
  pub url_blocklist: Vec<String>,
}

/// LLM 审核失败时的处理（SEC-12：不再放行）。没有「放行」选项：
/// 开了 LLM 审核却在审核失败时放行，等于攻击者把审核打挂就能绕过。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LlmFailureAction {
  /// 记为 Flag：先不公开，进审核队列等管理员通过后显示。
  #[default]
  Review,
  /// 记为 Block：拒绝提交，提示用户稍后再试。
  Reject,
}

/// `ModerationSettings::thresholds` 的可选覆盖。字段缺失时不影响其它字段。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ModerationThresholdsConfig {
  /// 风险分高于该阈值直接拦截（范围 `0.0..=1.0`，默认 `0.9`）。
  pub block_above: Option<f32>,
  /// 风险分高于该阈值进入人工审核队列（范围 `0.0..=1.0`，默认 `0.5`）。
  pub flag_above: Option<f32>,
}

/// 自定义导航栏条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct NavItem {
  /// 国际化词条 key 或字面显示文本。
  pub key: String,
  /// 点击跳转路由路径或外部 URL（如 `"/templates"` 或 `"https://dxui.dev/"`）。
  pub route: String,
  /// 是否在新标签页打开（未设置时：`http(s)://` 外链默认新开标签页，设为 `false` 可同标签页直达兄弟站点）。
  #[serde(default)]
  pub new_tab: Option<bool>,
}

impl NavItem {
  /// 判断该导航项是否应以 `target="_blank"` 在新标签页打开。
  pub fn opens_in_new_tab(&self) -> bool {
    self
      .new_tab
      .unwrap_or_else(|| self.route.starts_with("http://") || self.route.starts_with("https://"))
  }

  /// 生成导航跳转目标：当条目是显式配置为同标签页直达的兄弟外链（`http(s)://` 且 `new_tab == Some(false)`）时，
  /// 自动附带当前界面语言 `?lang=zh|en`（若原链接尚未声明 `lang` 参数），实现跨站点语言无缝延续。
  pub fn resolved_href(&self, lang: Language) -> String {
    let is_http = self.route.starts_with("http://") || self.route.starts_with("https://");
    if !is_http || self.new_tab != Some(false) {
      return self.route.clone();
    }
    let (without_frag, frag) = match self.route.split_once('#') {
      Some((base, f)) => (base, Some(f)),
      None => (self.route.as_str(), None),
    };
    let has_lang_param = without_frag
      .split_once('?')
      .is_some_and(|(_, q)| q.split('&').any(|kv| kv == "lang" || kv.starts_with("lang=")));
    if has_lang_param {
      return self.route.clone();
    }
    let sep = if without_frag.contains('?') { '&' } else { '?' };
    let code = lang.pick("zh", "en");
    match frag {
      Some(f) => format!("{without_frag}{sep}lang={code}#{f}"),
      None => format!("{without_frag}{sep}lang={code}"),
    }
  }
}

/// 登录认证配置（支持邮箱 OTP 与 OAuth 第三方授权，需 `accounts` 特性档位及对应 `SMTP_*` / `*_CLIENT_ID` 环境变量）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AuthSettings {
  /// 是否开启用户登录入口。
  #[serde(default)]
  pub enabled: bool,
  /// 启用的内置登录通道（`"email"` / `"github"` / `"google"` / `"discord"` / `"twitter"`），按登录弹窗显示顺序排列。
  #[serde(default)]
  pub providers: Vec<String>,
}

/// 会员自助购买配置（`site.json::membership`）。默认 `enabled: false`（零破坏兼容）。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MembershipSettings {
  /// 总开关：仅开启且至少存在一套有效套餐时，在 `/pricing` 与 Pro 课程付费墙展示自助购买入口。
  #[serde(default)]
  pub enabled: bool,
  /// 会员套餐列表（按配置顺序展示，支持 `one_time` 预付时长卡与 `recurring` Creem 周期订阅）。
  #[serde(default)]
  pub plans: Vec<MembershipPlan>,
}

impl MembershipSettings {
  /// 返回启用状态下通过校验且 ID 去重后的有效套餐列表（`enabled == false` 时返回空）。
  pub fn valid_plans(&self) -> Vec<&MembershipPlan> {
    if !self.enabled {
      return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    self.plans.iter().filter(|plan| plan.is_valid() && seen.insert(plan.id.as_str())).collect()
  }

  /// 在已启用的有效套餐中按 `id` 查找（供前台下单与展示使用）。
  pub fn find_plan(&self, id: &str) -> Option<&MembershipPlan> {
    self.valid_plans().into_iter().find(|plan| plan.id == id)
  }

  /// 在全部有效套餐中按 `id` 查找（不限 `enabled`，供历史订单展示与退款计算使用）。
  pub fn find_plan_any(&self, id: &str) -> Option<&MembershipPlan> {
    self.plans.iter().find(|plan| plan.id == id && plan.is_valid())
  }

  /// 按 Creem 商品 ID 反查套餐（供 `subscription.*` webhook 同步 `plan_id`）。
  pub fn find_plan_by_creem_product(&self, product_id: &str) -> Option<&MembershipPlan> {
    let target = product_id.trim();
    if target.is_empty() {
      return None;
    }
    self
      .plans
      .iter()
      .find(|plan| plan.is_valid() && plan.creem_product_id_or_none() == Some(target))
  }
}

/// 单个 Pro 会员套餐配置。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct MembershipPlan {
  /// 套餐唯一标识（安全 slug，如 `"pro-monthly"`、`"pro-yearly"`、`"pro-lifetime"`）。
  pub id: String,
  /// 套餐名称（中文或默认语言）。
  pub name: String,
  /// 套餐名称英文覆盖（可选）。
  #[serde(default)]
  pub name_en: Option<String>,
  /// 套餐简介（中文或默认语言）。
  #[serde(default)]
  pub description: String,
  /// 套餐简介英文覆盖（可选）。
  #[serde(default)]
  pub description_en: Option<String>,
  /// 计费模式：`"one_time"`（预付时长卡，默认）或 `"recurring"`（Creem 自动续费订阅）。
  #[serde(default = "default_billing_mode")]
  pub billing_mode: String,
  /// 有效时长（天）：`one_time` 必填 `1..=36500`；`recurring` 可选（0..=36500，实际到期日以网关周期为准）。
  #[serde(default)]
  pub duration_days: i64,
  /// 主价格（分，CNY 为人民币分；设 `0` 表示仅通过 `price_usd` 售卖）。
  #[serde(default)]
  pub price: i64,
  /// 主价格币种（默认 `"CNY"`）。
  #[serde(default = "default_currency")]
  pub currency: String,
  /// 海外价格（美分，可选；Creem 渠道必填 `> 0`）。
  #[serde(default)]
  pub price_usd: Option<i64>,
  /// Creem 商品 ID（`recurring` 必填；`one_time` 可选，缺省回退 `CREEM_DEFAULT_PRODUCT_ID`）。
  #[serde(default)]
  pub creem_product_id: Option<String>,
  /// 权益要点列表（中文或默认语言）。
  #[serde(default)]
  pub features: Vec<String>,
  /// 权益要点列表英文覆盖（可选）。
  #[serde(default)]
  pub features_en: Vec<String>,
  /// 可选高亮角标（如 `"最受欢迎"` / `"省 30%"`）。
  #[serde(default)]
  pub badge: Option<String>,
  /// 可选高亮角标英文覆盖。
  #[serde(default)]
  pub badge_en: Option<String>,
  /// 是否作为推荐套餐高亮展示。
  #[serde(default)]
  pub highlight: bool,
}

impl Default for MembershipPlan {
  fn default() -> Self {
    Self {
      id: String::new(),
      name: String::new(),
      name_en: None,
      description: String::new(),
      description_en: None,
      billing_mode: default_billing_mode(),
      duration_days: 0,
      price: 0,
      currency: default_currency(),
      price_usd: None,
      creem_product_id: None,
      features: Vec::new(),
      features_en: Vec::new(),
      badge: None,
      badge_en: None,
      highlight: false,
    }
  }
}

impl MembershipPlan {
  /// 是否为周期订阅套餐（目前仅走 Creem 周期扣款）。
  pub fn is_recurring(&self) -> bool {
    self.billing_mode.trim() == "recurring"
  }

  /// 是否为预付时长卡套餐（支持微信/支付宝/Stripe/Creem 一次性购买）。
  pub fn is_one_time(&self) -> bool {
    let mode = self.billing_mode.trim();
    mode.is_empty() || mode == "one_time"
  }

  /// 返回非空 Creem 商品 ID。
  pub fn creem_product_id_or_none(&self) -> Option<&str> {
    non_empty_str(self.creem_product_id.as_deref())
  }

  /// 返回有效的美元标价（美分）。
  pub fn usd_price_cents(&self) -> Option<i64> {
    if let Some(usd) = self.price_usd {
      (usd > 0).then_some(usd)
    } else if self.currency.trim().eq_ignore_ascii_case("USD") && self.price > 0 {
      Some(self.price)
    } else {
      None
    }
  }

  /// 返回有效的人民币标价（分）。
  pub fn cny_price_cents(&self) -> Option<i64> {
    (self.currency.trim().eq_ignore_ascii_case("CNY") && self.price > 0).then_some(self.price)
  }

  /// 套餐配置是否合法（供服务端校验、前台展示过滤与启动自检共用）。
  pub fn is_valid(&self) -> bool {
    if !crate::utils::is_safe_slug(&self.id) || non_empty_str(Some(self.name.as_str())).is_none() {
      return false;
    }
    if self.price < 0 || self.price_usd.is_some_and(|u| u <= 0) {
      return false;
    }
    if self.is_recurring() {
      self.creem_product_id_or_none().is_some()
        && self.usd_price_cents().is_some()
        && (0..=36_500).contains(&self.duration_days)
    } else if self.is_one_time() {
      (1..=36_500).contains(&self.duration_days)
        && (self.price > 0 || self.price_usd.is_some_and(|u| u > 0))
    } else {
      false
    }
  }

  pub fn name_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.name_en.as_deref()).unwrap_or(&self.name),
      Language::Zh => &self.name,
    }
  }

  pub fn description_for(&self, lang: Language) -> &str {
    match lang {
      Language::En => non_empty_str(self.description_en.as_deref()).unwrap_or(&self.description),
      Language::Zh => &self.description,
    }
  }

  pub fn badge_for(&self, lang: Language) -> Option<&str> {
    match lang {
      Language::En => {
        non_empty_str(self.badge_en.as_deref()).or_else(|| non_empty_str(self.badge.as_deref()))
      }
      Language::Zh => non_empty_str(self.badge.as_deref()),
    }
  }

  pub fn features_for(&self, lang: Language) -> &[String] {
    match lang {
      Language::En if !self.features_en.is_empty() => &self.features_en,
      _ => &self.features,
    }
  }
}

impl SiteConfig {
  /// 从路径读取并解析 site.json（无缓存，每次磁盘 IO）。
  ///
  /// 适用于写后立即重读等必须绕过缓存的场景（admin 保存配置）；
  /// 读多写少的热路径请用 [`SiteConfig::load_cached`]。
  ///
  /// 返回统一的 [`crate::error::AppResult`]，底层 IO 失败会变为
  /// `AppError::Io`，不合法 JSON 会变为 `AppError::Validation`。
  pub fn from_file(path: &str) -> crate::error::AppResult<Self> {
    let content = std::fs::read_to_string(path)?;
    let config: SiteConfig = serde_json::from_str(&content)?;
    Ok(config)
  }

  /// S10（风险 R11）：按 (path, mtime) 缓存的统一读取入口。
  ///
  /// 此前多处 server fn（主题 CSS / 布局 / feed / auth）每次请求都
  /// `from_file` 直读磁盘 + serde 解析。改用本入口后：
  /// - mtime 未变 → 直接 clone Arc（一次 metadata 系统调用，无读盘/解析）
  /// - mtime 变化（admin 保存 / 手改文件）→ 自动重读，无需显式失效
  ///
  /// 缓存 key 为路径字符串；实际部署只有一个 site.json，表容量恒为 1。
  pub fn load_cached(path: &str) -> crate::error::AppResult<std::sync::Arc<Self>> {
    use std::sync::Arc;

    let mtime = std::fs::metadata(path)?.modified()?;
    let cache = site_config_cache();

    if let Ok(guard) = cache.lock() {
      if let Some(entry) = guard.get(path) {
        if entry.mtime == mtime {
          return Ok(entry.cfg.clone());
        }
      }
    }

    // 未命中 / mtime 变化 → 锁外重读，写回缓存（锁失败仅跳过本次缓存）。
    let cfg = Arc::new(Self::from_file(path)?);
    if let Ok(mut guard) = cache.lock() {
      guard.insert(path.to_string(), CachedSiteConfigEntry { mtime, cfg: cfg.clone() });
    }
    Ok(cfg)
  }

  /// E5.3：显式清空 `site.json` 内存缓存（供 `SIGHUP` 内容热刷新或同秒覆盖写后强制重读）。
  pub fn invalidate_cache() {
    if let Ok(mut guard) = site_config_cache().lock() {
      guard.clear();
    }
  }

  /// 编译期内嵌的 `assets/site.json` 配置（回退基线与 Schema 对齐测试用）。
  /// 解析失败时回退到 [`SiteConfig::default`]。
  pub fn embedded() -> &'static Self {
    use std::sync::OnceLock;
    static EMBEDDED: OnceLock<SiteConfig> = OnceLock::new();
    EMBEDDED.get_or_init(|| {
      serde_json::from_str::<SiteConfig>(include_str!("../../../assets/site.json"))
        .unwrap_or_default()
    })
  }

  /// 序列化为紧凑 JSON 字符串（用于完整配置导出；`modules` 使用 `BTreeMap` 保证键序确定性）。
  pub fn to_json(&self) -> String {
    serde_json::to_string(self).unwrap_or_default()
  }

  /// [L1] 序列化面向公开浏览器的脱敏站点配置（用于 SSR `<meta name="dp-site-config">` 注入）：
  /// 剔除服务端审核内部配置（阈值、失败策略、完整 `url_blocklist`），避免向攻击者暴露审核规则。
  pub fn to_public_json(&self) -> String {
    let mut public = self.clone();
    public.moderation = ModerationSettings::default();
    serde_json::to_string(&public).unwrap_or_default()
  }

  /// 从 SSR 注入的紧凑 JSON 字符串反序列化运行期站点配置。
  pub fn from_json(raw: &str) -> Option<Self> {
    serde_json::from_str(raw).ok()
  }

  /// WASM 客户端启动水合入口：在 `dioxus::launch` 前从 SSR 注入的 `<meta name="dp-site-config">`
  /// 初始化运行期配置，使零编译 Docker 镜像挂载外部 `/app/content/site.json` 时 SSR 与水合完全一致。
  pub fn init_hydrated(cfg: SiteConfig) {
    let _ = hydrated_slot().set(std::sync::Arc::new(cfg));
  }

  /// 当前生效的站点配置：
  /// - 服务端 / 原生目标：走 [`crate::utils::site_json_path`] + [`Self::load_cached`]（支持挂载 `/app/content/site.json` 零编译覆盖与热修改），失败时回退 [`Self::embedded`]。
  /// - WASM 客户端：优先读 [`Self::init_hydrated`] 注入的 SSR 同源配置，未注入时回退 [`Self::embedded`]。
  pub fn active() -> std::sync::Arc<Self> {
    #[cfg(target_arch = "wasm32")]
    {
      if let Some(cfg) = hydrated_slot().get() {
        return cfg.clone();
      }
      std::sync::Arc::new(Self::embedded().clone())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
      let path = crate::utils::site_json_path();
      if let Some(p) = path.to_str() {
        if let Ok(cfg) = Self::load_cached(p) {
          return cfg;
        }
      }
      std::sync::Arc::new(Self::embedded().clone())
    }
  }

  /// 站点名称（为空或全空白时回退到 [`DEFAULT_SITE_NAME`]）。
  pub fn site_name_or_default(&self) -> &str {
    non_empty_str(Some(self.site_name.as_str())).unwrap_or(DEFAULT_SITE_NAME)
  }

  /// 默认界面语言枚举（仅 `"en"` 识别为英文，其余回退中文）。
  pub fn default_language_enum(&self) -> Language {
    if self.default_language.trim().eq_ignore_ascii_case("en") {
      Language::En
    } else {
      Language::Zh
    }
  }

  /// 站点图标路径（为空时回退到 [`DEFAULT_FAVICON`]）。
  pub fn favicon_or_default(&self) -> &str {
    non_empty_str(Some(self.favicon.as_str())).unwrap_or(DEFAULT_FAVICON)
  }

  /// 16×16 PNG 图标路径（未配置或为空字符串时返回 `None`）。
  pub fn favicon_16_url(&self) -> Option<&str> {
    non_empty_str(self.favicon_16.as_deref())
  }

  /// 32×32 PNG 图标路径（未配置或为空字符串时返回 `None`）。
  pub fn favicon_32_url(&self) -> Option<&str> {
    non_empty_str(self.favicon_32.as_deref())
  }

  /// Apple Touch Icon 路径（未配置或为空字符串时返回 `None`）。
  pub fn apple_touch_icon_url(&self) -> Option<&str> {
    non_empty_str(self.apple_touch_icon.as_deref())
  }

  /// Web App Manifest 路径（未配置或为空字符串时返回 `None`）。
  pub fn manifest_url(&self) -> Option<&str> {
    non_empty_str(self.manifest.as_deref())
  }

  /// 顶栏浅色/默认 Logo 路径（未配置或为空字符串时返回 `None`）。
  pub fn logo_url(&self) -> Option<&str> {
    non_empty_str(self.logo.as_deref())
  }

  /// 顶栏深色模式 Logo 路径（未配置或为空字符串时返回 `None`）。
  pub fn logo_dark_url(&self) -> Option<&str> {
    non_empty_str(self.logo_dark.as_deref())
  }

  /// 紧凑顶栏 / 窄屏独立品牌图标路径（未配置或为空字符串时返回 `None`）。
  pub fn logo_mobile_url(&self) -> Option<&str> {
    non_empty_str(self.logo_mobile.as_deref())
  }

  /// 默认社交分享图路径（为空时回退到 [`DEFAULT_OG_IMAGE`]）。
  pub fn og_image_or_default(&self) -> &str {
    non_empty_str(Some(self.og_image.as_str())).unwrap_or(DEFAULT_OG_IMAGE)
  }

  /// 可选 Twitter / X 账号（未配置或为空字符串时返回 `None`）。
  pub fn twitter_handle_or_none(&self) -> Option<&str> {
    non_empty_str(self.twitter_handle.as_deref())
  }

  /// 案例页「提交案例」按钮链接（未配置或为空字符串时返回 `None`）。
  pub fn submit_case_url_or_none(&self) -> Option<&str> {
    non_empty_str(self.submit_case_url.as_deref())
  }

  /// 首页 Hero 主标题：优先取 `site.json::hero` 对应语言字段，留空回退 `i18n` 的 `hero.title`。
  pub fn hero_title(&self, lang: Language) -> String {
    let custom = match lang {
      Language::En => non_empty_str(self.hero.title_en.as_deref()),
      Language::Zh => non_empty_str(self.hero.title.as_deref()),
    };
    custom.map(str::to_string).unwrap_or_else(|| crate::i18n::t(lang, "hero.title"))
  }

  /// 首页 Hero 副标题：优先取 `site.json::hero` 对应语言字段，留空回退 `i18n` 的 `hero.subtitle`。
  pub fn hero_subtitle(&self, lang: Language) -> String {
    let custom = match lang {
      Language::En => non_empty_str(self.hero.subtitle_en.as_deref()),
      Language::Zh => non_empty_str(self.hero.subtitle.as_deref()),
    };
    custom.map(str::to_string).unwrap_or_else(|| crate::i18n::t(lang, "hero.subtitle"))
  }

  /// 页脚口号：优先取 `site.json::footer` 对应语言字段，留空回退 `i18n` 的 `footer.tagline`。
  pub fn footer_tagline(&self, lang: Language) -> String {
    let custom = match lang {
      Language::En => non_empty_str(self.footer.tagline_en.as_deref()),
      Language::Zh => non_empty_str(self.footer.tagline.as_deref()),
    };
    custom.map(str::to_string).unwrap_or_else(|| crate::i18n::t(lang, "footer.tagline"))
  }

  /// 页脚版权主体（未配置 `footer.copyright` 时回退到站名）。
  pub fn footer_copyright(&self) -> &str {
    non_empty_str(self.footer.copyright.as_deref()).unwrap_or_else(|| self.site_name_or_default())
  }

  /// 页脚 ICP 备案号及跳转链接（`footer.icp` 非空时返回 `Some((icp, url))`）。
  pub fn footer_icp(&self) -> Option<(&str, &str)> {
    let icp = non_empty_str(self.footer.icp.as_deref())?;
    let url = non_empty_str(self.footer.icp_url.as_deref()).unwrap_or(DEFAULT_ICP_URL);
    Some((icp, url))
  }

  /// 页脚客服/支持邮箱（经格式校验，未配置或非法时返回 `None`）。
  pub fn footer_support_email(&self) -> Option<&str> {
    non_empty_str(self.footer.support_email.as_deref()).filter(|e| is_valid_support_email(e))
  }

  /// 首页 Hero 顶部胶囊标：优先取对应语言，英文未配时回退中文。
  pub fn hero_badge(&self, lang: Language) -> Option<&str> {
    match lang {
      Language::En => non_empty_str(self.hero.badge_en.as_deref())
        .or_else(|| non_empty_str(self.hero.badge.as_deref())),
      Language::Zh => non_empty_str(self.hero.badge.as_deref()),
    }
  }

  /// 首页一键复制终端命令。
  pub fn hero_install_command(&self) -> Option<&str> {
    non_empty_str(self.hero.install_command.as_deref())
  }

  /// 首页主行动按钮 `(文案, 链接)`；链接为空时不展示。
  pub fn hero_primary_cta(&self, lang: Language) -> Option<(&str, &str)> {
    let href = non_empty_str(self.hero.primary_cta_href.as_deref())?;
    let text = match lang {
      Language::En => non_empty_str(self.hero.primary_cta_text_en.as_deref())
        .or_else(|| non_empty_str(self.hero.primary_cta_text.as_deref()))?,
      Language::Zh => non_empty_str(self.hero.primary_cta_text.as_deref())?,
    };
    Some((text, href))
  }

  /// 首页次行动按钮 `(文案, 链接)`；链接为空时不展示。
  pub fn hero_secondary_cta(&self, lang: Language) -> Option<(&str, &str)> {
    let href = non_empty_str(self.hero.secondary_cta_href.as_deref())?;
    let text = match lang {
      Language::En => non_empty_str(self.hero.secondary_cta_text_en.as_deref())
        .or_else(|| non_empty_str(self.hero.secondary_cta_text.as_deref()))?,
      Language::Zh => non_empty_str(self.hero.secondary_cta_text.as_deref())?,
    };
    Some((text, href))
  }

  /// 根据文档相对源文件路径（如 `"guide/intro/index.md"`）拼出完整编辑链接。
  pub fn docs_edit_url(&self, source_file: &str) -> Option<String> {
    let base = non_empty_str(self.docs_edit_url_base.as_deref())?.trim_end_matches('/');
    let rel = non_empty_str(Some(source_file))?.trim_start_matches('/');
    Some(format!("{base}/{rel}"))
  }

  /// 从 `footer.social` 中提取首个 GitHub 仓库/组织链接（供文档顶栏右上角图标使用）。
  pub fn github_repo_url(&self) -> Option<&str> {
    self
      .footer
      .social
      .iter()
      .find(|s| {
        let u = s.url.trim();
        !u.is_empty()
          && (s.label.trim().eq_ignore_ascii_case("github") || u.starts_with("https://github.com/"))
      })
      .map(|s| s.url.trim())
  }

  /// 当前布局名（空字符串回退到 `"classic"`）。
  pub fn active_layout_or_default(&self) -> &str {
    if self.active_layout.is_empty() {
      DEFAULT_LAYOUT
    } else {
      self.active_layout.as_str()
    }
  }
}

struct CachedSiteConfigEntry {
  mtime: std::time::SystemTime,
  cfg: std::sync::Arc<SiteConfig>,
}

fn site_config_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, CachedSiteConfigEntry>> {
  use std::collections::HashMap;
  use std::sync::{Mutex, OnceLock};
  static CACHE: OnceLock<Mutex<HashMap<String, CachedSiteConfigEntry>>> = OnceLock::new();
  CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `site.json` 静态体检告警项（纯数据返回，便于单测与后续 CLI 复用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDiagnostic {
  /// JSON 字段路径（如 `"layout"`、`"hero.titel"`、`"logo"`）。
  pub field: String,
  /// 排障说明文案。
  pub message: String,
}

const KNOWN_ROOT_KEYS: &[&str] = &[
  "$schema",
  "site_name",
  "site_description",
  "theme",
  "available_themes",
  "active_layout",
  "default_language",
  "author",
  "favicon",
  "favicon_16",
  "favicon_32",
  "apple_touch_icon",
  "manifest",
  "logo",
  "logo_dark",
  "logo_mobile",
  "logo_wordmark",
  "og_image",
  "twitter_handle",
  "submit_case_url",
  "docs_edit_url_base",
  "announcement",
  "hero",
  "features",
  "footer",
  "podcast",
  "annotations",
  "navigation",
  "auth",
  "modules",
  "moderation",
  "membership",
];

const KNOWN_ANNOUNCEMENT_KEYS: &[&str] = &["id", "text", "text_en", "href"];
const KNOWN_HERO_KEYS: &[&str] = &[
  "badge",
  "badge_en",
  "title",
  "title_en",
  "subtitle",
  "subtitle_en",
  "install_command",
  "primary_cta_text",
  "primary_cta_text_en",
  "primary_cta_href",
  "secondary_cta_text",
  "secondary_cta_text_en",
  "secondary_cta_href",
];
const KNOWN_FEATURE_KEYS: &[&str] =
  &["icon", "title", "title_en", "description", "description_en", "href"];
const KNOWN_FOOTER_KEYS: &[&str] = &[
  "tagline",
  "tagline_en",
  "copyright",
  "icp",
  "icp_url",
  "support_email",
  "legal_links",
  "social",
  "columns",
];
const KNOWN_SOCIAL_KEYS: &[&str] = &["label", "url"];
const KNOWN_FOOTER_COL_KEYS: &[&str] = &["title", "title_en", "links"];
const KNOWN_FOOTER_LINK_KEYS: &[&str] = &["label", "label_en", "href"];
const KNOWN_PODCAST_KEYS: &[&str] = &["platforms"];
const KNOWN_PODCAST_PLATFORM_KEYS: &[&str] = &["label", "label_en", "url"];
const KNOWN_ANNOTATIONS_KEYS: &[&str] = &["course", "doc", "blog"];
const KNOWN_NAV_KEYS: &[&str] = &["key", "route", "new_tab"];
const KNOWN_AUTH_KEYS: &[&str] = &["enabled", "providers"];
const KNOWN_MODULE_KEYS: &[&str] = &["enabled"];
const KNOWN_MODERATION_KEYS: &[&str] =
  &["enabled", "llm_review", "on_llm_failure", "thresholds", "url_blocklist"];
const KNOWN_THRESHOLDS_KEYS: &[&str] = &["block_above", "flag_above"];
const KNOWN_MEMBERSHIP_KEYS: &[&str] = &["enabled", "plans"];
const KNOWN_MEMBERSHIP_PLAN_KEYS: &[&str] = &[
  "id",
  "name",
  "name_en",
  "description",
  "description_en",
  "billing_mode",
  "duration_days",
  "price",
  "currency",
  "price_usd",
  "creem_product_id",
  "features",
  "features_en",
  "badge",
  "badge_en",
  "highlight",
];

fn check_object_keys(
  obj: &serde_json::Map<String, serde_json::Value>,
  prefix: &str,
  known: &[&str],
  out: &mut Vec<ConfigDiagnostic>,
) {
  for key in obj.keys() {
    if !known.contains(&key.as_str()) {
      let field = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
      out.push(ConfigDiagnostic {
        field,
        message: "unknown field in site.json (ignored; check for typos)".to_string(),
      });
    }
  }
}

/// 诊断一份 `site.json` 原始文本：检查未知/拼写错误字段、非法枚举值及缺失的本地 `/images/*` 资产。
pub fn diagnose_site_json(
  raw_json: &str,
  asset_root: Option<&std::path::Path>,
  content_root: Option<&std::path::Path>,
) -> Vec<ConfigDiagnostic> {
  let mut diags = Vec::new();
  let val: serde_json::Value = match serde_json::from_str(raw_json) {
    Ok(v) => v,
    Err(err) => {
      diags.push(ConfigDiagnostic {
        field: "<root>".to_string(),
        message: format!("invalid JSON syntax: {err}"),
      });
      return diags;
    }
  };

  let Some(root_obj) = val.as_object() else {
    diags.push(ConfigDiagnostic {
      field: "<root>".to_string(),
      message: "site.json root must be a JSON object".to_string(),
    });
    return diags;
  };

  check_object_keys(root_obj, "", KNOWN_ROOT_KEYS, &mut diags);

  if let Some(ann) = root_obj.get("announcement").and_then(|v| v.as_object()) {
    check_object_keys(ann, "announcement", KNOWN_ANNOUNCEMENT_KEYS, &mut diags);
  }
  if let Some(hero) = root_obj.get("hero").and_then(|v| v.as_object()) {
    check_object_keys(hero, "hero", KNOWN_HERO_KEYS, &mut diags);
  }
  if let Some(features) = root_obj.get("features").and_then(|v| v.as_array()) {
    for (idx, item) in features.iter().enumerate() {
      if let Some(obj) = item.as_object() {
        check_object_keys(obj, &format!("features[{idx}]"), KNOWN_FEATURE_KEYS, &mut diags);
      }
    }
  }
  if let Some(footer) = root_obj.get("footer").and_then(|v| v.as_object()) {
    check_object_keys(footer, "footer", KNOWN_FOOTER_KEYS, &mut diags);
    if let Some(legal) = footer.get("legal_links").and_then(|v| v.as_array()) {
      for (idx, item) in legal.iter().enumerate() {
        if let Some(obj) = item.as_object() {
          check_object_keys(
            obj,
            &format!("footer.legal_links[{idx}]"),
            KNOWN_FOOTER_LINK_KEYS,
            &mut diags,
          );
        }
      }
    }
    if let Some(social) = footer.get("social").and_then(|v| v.as_array()) {
      for (idx, item) in social.iter().enumerate() {
        if let Some(obj) = item.as_object() {
          check_object_keys(obj, &format!("footer.social[{idx}]"), KNOWN_SOCIAL_KEYS, &mut diags);
        }
      }
    }
    if let Some(cols) = footer.get("columns").and_then(|v| v.as_array()) {
      for (c_idx, col) in cols.iter().enumerate() {
        if let Some(col_obj) = col.as_object() {
          check_object_keys(
            col_obj,
            &format!("footer.columns[{c_idx}]"),
            KNOWN_FOOTER_COL_KEYS,
            &mut diags,
          );
          if let Some(links) = col_obj.get("links").and_then(|v| v.as_array()) {
            for (l_idx, link) in links.iter().enumerate() {
              if let Some(l_obj) = link.as_object() {
                check_object_keys(
                  l_obj,
                  &format!("footer.columns[{c_idx}].links[{l_idx}]"),
                  KNOWN_FOOTER_LINK_KEYS,
                  &mut diags,
                );
              }
            }
          }
        }
      }
    }
  }
  if let Some(podcast) = root_obj.get("podcast").and_then(|v| v.as_object()) {
    check_object_keys(podcast, "podcast", KNOWN_PODCAST_KEYS, &mut diags);
    if let Some(platforms) = podcast.get("platforms").and_then(|v| v.as_array()) {
      for (idx, item) in platforms.iter().enumerate() {
        if let Some(obj) = item.as_object() {
          check_object_keys(
            obj,
            &format!("podcast.platforms[{idx}]"),
            KNOWN_PODCAST_PLATFORM_KEYS,
            &mut diags,
          );
        }
      }
    }
  }
  if let Some(ann_cfg) = root_obj.get("annotations").and_then(|v| v.as_object()) {
    check_object_keys(ann_cfg, "annotations", KNOWN_ANNOTATIONS_KEYS, &mut diags);
  }
  if let Some(nav) = root_obj.get("navigation").and_then(|v| v.as_array()) {
    for (idx, item) in nav.iter().enumerate() {
      if let Some(obj) = item.as_object() {
        check_object_keys(obj, &format!("navigation[{idx}]"), KNOWN_NAV_KEYS, &mut diags);
      }
    }
  }
  if let Some(auth) = root_obj.get("auth").and_then(|v| v.as_object()) {
    check_object_keys(auth, "auth", KNOWN_AUTH_KEYS, &mut diags);
  }
  if let Some(modules) = root_obj.get("modules").and_then(|v| v.as_object()) {
    for (mod_id, mod_val) in modules {
      if let Some(mod_obj) = mod_val.as_object() {
        check_object_keys(mod_obj, &format!("modules.{mod_id}"), KNOWN_MODULE_KEYS, &mut diags);
      }
    }
  }
  if let Some(moderation) = root_obj.get("moderation").and_then(|v| v.as_object()) {
    check_object_keys(moderation, "moderation", KNOWN_MODERATION_KEYS, &mut diags);
    if let Some(th) = moderation.get("thresholds").and_then(|v| v.as_object()) {
      check_object_keys(th, "moderation.thresholds", KNOWN_THRESHOLDS_KEYS, &mut diags);
    }
  }
  if let Some(membership) = root_obj.get("membership").and_then(|v| v.as_object()) {
    check_object_keys(membership, "membership", KNOWN_MEMBERSHIP_KEYS, &mut diags);
    if let Some(plans) = membership.get("plans").and_then(|v| v.as_array()) {
      for (idx, plan) in plans.iter().enumerate() {
        if let Some(obj) = plan.as_object() {
          check_object_keys(
            obj,
            &format!("membership.plans[{idx}]"),
            KNOWN_MEMBERSHIP_PLAN_KEYS,
            &mut diags,
          );
        }
      }
    }
  }

  let cfg: SiteConfig = match serde_json::from_value(val) {
    Ok(c) => c,
    Err(err) => {
      diags.push(ConfigDiagnostic {
        field: "<schema>".to_string(),
        message: format!("type mismatch against SiteConfig: {err}"),
      });
      return diags;
    }
  };

  let layout = cfg.active_layout.trim();
  if !layout.is_empty() && !matches!(layout, "classic" | "docs" | "minimal") {
    diags.push(ConfigDiagnostic {
      field: "active_layout".to_string(),
      message: format!(
        "unknown layout {layout:?} (expected \"classic\", \"docs\", or \"minimal\")"
      ),
    });
  }

  let lang = cfg.default_language.trim();
  if !lang.is_empty() && !lang.eq_ignore_ascii_case("zh") && !lang.eq_ignore_ascii_case("en") {
    diags.push(ConfigDiagnostic {
      field: "default_language".to_string(),
      message: format!(
        "unknown language {lang:?} (expected \"zh\" or \"en\"; falling back to \"zh\")"
      ),
    });
  }

  let theme = cfg.theme.trim();
  if !theme.is_empty() && crate::engines::theme::find_theme(theme).is_none() {
    diags.push(ConfigDiagnostic {
      field: "theme".to_string(),
      message: format!(
        "unknown builtin theme {theme:?} (falling back to {:?})",
        crate::engines::theme::THEMES[0].id
      ),
    });
  }

  for item in &cfg.available_themes {
    let trimmed = item.trim();
    if trimmed.is_empty() || crate::engines::theme::find_theme(trimmed).is_none() {
      diags.push(ConfigDiagnostic {
        field: "available_themes".to_string(),
        message: format!("unknown builtin theme {trimmed:?} in available_themes (ignored)"),
      });
    }
  }

  for provider in &cfg.auth.providers {
    let trimmed = provider.trim();
    if trimmed != crate::auth::EMAIL_PROVIDER_ID
      && crate::auth::Provider::from_id(trimmed).is_none()
    {
      diags.push(ConfigDiagnostic {
        field: "auth.providers".to_string(),
        message: format!("unknown auth provider {trimmed:?} (ignored)"),
      });
    }
  }

  if let Some(raw_email) = non_empty_str(cfg.footer.support_email.as_deref()) {
    if !is_valid_support_email(raw_email) {
      diags.push(ConfigDiagnostic {
        field: "footer.support_email".to_string(),
        message: format!("invalid support email address {raw_email:?} (ignored)"),
      });
    }
  }

  for (idx, link) in cfg.footer.legal_links.iter().enumerate() {
    if non_empty_str(Some(link.label.as_str())).is_none() {
      diags.push(ConfigDiagnostic {
        field: format!("footer.legal_links[{idx}].label"),
        message: "footer legal link label must not be empty (entry ignored)".to_string(),
      });
    }
    if link.safe_href().is_none() {
      diags.push(ConfigDiagnostic {
        field: format!("footer.legal_links[{idx}].href"),
        message: format!(
          "footer legal link href {:?} must be a relative /path, http(s)://, or mailto: URL (entry ignored)",
          link.href
        ),
      });
    }
  }

  for (idx, platform) in cfg.podcast.platforms.iter().enumerate() {
    if non_empty_str(Some(platform.label.as_str())).is_none() {
      diags.push(ConfigDiagnostic {
        field: format!("podcast.platforms[{idx}].label"),
        message: "podcast platform label must not be empty (entry ignored)".to_string(),
      });
    }
    if platform.safe_url().is_none() {
      diags.push(ConfigDiagnostic {
        field: format!("podcast.platforms[{idx}].url"),
        message: format!(
          "podcast platform url {:?} must be a valid https:// URL (entry ignored)",
          platform.url
        ),
      });
    }
  }

  let mut seen_plan_ids = std::collections::HashSet::new();
  for (idx, plan) in cfg.membership.plans.iter().enumerate() {
    let prefix = format!("membership.plans[{idx}]");
    if !crate::utils::is_safe_slug(&plan.id) {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.id"),
        message: format!("invalid membership plan slug {:?} (plan ignored)", plan.id),
      });
    } else if !seen_plan_ids.insert(plan.id.as_str()) {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.id"),
        message: format!("duplicate membership plan id {:?} (duplicate ignored)", plan.id),
      });
    }
    if non_empty_str(Some(plan.name.as_str())).is_none() {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.name"),
        message: "membership plan name must not be empty (plan ignored)".to_string(),
      });
    }
    if !plan.is_one_time() && !plan.is_recurring() {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.billing_mode"),
        message: format!(
          "unknown billing_mode {:?} (expected \"one_time\" or \"recurring\")",
          plan.billing_mode
        ),
      });
    }
    if plan.price < 0 {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.price"),
        message: "membership plan price must not be negative (plan ignored)".to_string(),
      });
    }
    if plan.price_usd.is_some_and(|u| u <= 0) {
      diags.push(ConfigDiagnostic {
        field: format!("{prefix}.price_usd"),
        message: "membership plan price_usd must be positive when set (plan ignored)".to_string(),
      });
    }
    if plan.is_recurring() {
      if plan.creem_product_id_or_none().is_none() {
        diags.push(ConfigDiagnostic {
          field: format!("{prefix}.creem_product_id"),
          message: "recurring membership plan requires creem_product_id (plan ignored)".to_string(),
        });
      }
      if plan.usd_price_cents().is_none() {
        diags.push(ConfigDiagnostic {
          field: format!("{prefix}.price_usd"),
          message: "recurring membership plan requires a positive USD price (plan ignored)"
            .to_string(),
        });
      }
      if !(0..=36_500).contains(&plan.duration_days) {
        diags.push(ConfigDiagnostic {
          field: format!("{prefix}.duration_days"),
          message: "recurring membership duration_days must be in 0..=36500 (plan ignored)"
            .to_string(),
        });
      }
    } else if plan.is_one_time() {
      if !(1..=36_500).contains(&plan.duration_days) {
        diags.push(ConfigDiagnostic {
          field: format!("{prefix}.duration_days"),
          message: "one_time membership plan requires duration_days in 1..=36500 (plan ignored)"
            .to_string(),
        });
      }
      if plan.price <= 0 && plan.price_usd.is_none_or(|u| u <= 0) {
        diags.push(ConfigDiagnostic {
          field: format!("{prefix}.price"),
          message: "one_time membership plan requires positive price or price_usd (plan ignored)"
            .to_string(),
        });
      }
    }
  }

  if let Some(assets) = asset_root {
    let image_fields: [(&str, Option<&str>); 9] = [
      ("favicon", non_empty_str(Some(cfg.favicon.as_str()))),
      ("favicon_16", cfg.favicon_16_url()),
      ("favicon_32", cfg.favicon_32_url()),
      ("apple_touch_icon", cfg.apple_touch_icon_url()),
      ("manifest", cfg.manifest_url()),
      ("logo", cfg.logo_url()),
      ("logo_dark", cfg.logo_dark_url()),
      ("logo_mobile", cfg.logo_mobile_url()),
      ("og_image", non_empty_str(Some(cfg.og_image.as_str()))),
    ];
    for (field, url_opt) in image_fields {
      let Some(url) = url_opt else { continue };
      let clean = url.split(['?', '#']).next().unwrap_or(url);
      if let Some(rel) = clean.strip_prefix("/images/") {
        if rel.is_empty() || rel.contains("..") {
          diags.push(ConfigDiagnostic {
            field: field.to_string(),
            message: format!("invalid /images/ path {url:?}"),
          });
          continue;
        }
        let in_assets = assets.join("images").join(rel).is_file();
        let in_content = content_root.is_some_and(|c| c.join("images").join(rel).is_file());
        if !in_assets && !in_content {
          diags.push(ConfigDiagnostic {
            field: field.to_string(),
            message: format!(
              "referenced file {url:?} not found under assets/images or CONTENT_DIR/images"
            ),
          });
        }
      }
    }
  }

  diags
}

fn hydrated_slot() -> &'static std::sync::OnceLock<std::sync::Arc<SiteConfig>> {
  static HYDRATED: std::sync::OnceLock<std::sync::Arc<SiteConfig>> = std::sync::OnceLock::new();
  &HYDRATED
}

/// 启动期一次性读取生效的 `site.json` 并输出 `tracing::warn!` 体检告警（不阻塞启动）。
pub fn log_startup_diagnostics(
  asset_root: &std::path::Path,
  content_root: Option<&std::path::Path>,
) {
  let site_path = crate::utils::site_json_path_in(asset_root, content_root);

  match std::fs::read_to_string(&site_path) {
    Ok(raw) => {
      let diags = diagnose_site_json(&raw, Some(asset_root), content_root);
      for d in diags {
        tracing::warn!(
          path = %site_path.display(),
          field = %d.field,
          "startup config check: {}",
          d.message
        );
      }
    }
    Err(err) => {
      tracing::warn!(
        path = %site_path.display(),
        error = %err,
        "startup config check: cannot read site.json, using embedded/default settings"
      );
    }
  }
}

impl Default for SiteConfig {
  fn default() -> Self {
    Self {
      site_name: DEFAULT_SITE_NAME.to_string(),
      site_description: String::new(),
      theme: default_theme(),
      available_themes: Vec::new(),
      active_layout: DEFAULT_LAYOUT.to_string(),
      default_language: default_language(),
      author: String::new(),
      favicon: default_favicon(),
      favicon_16: None,
      favicon_32: None,
      apple_touch_icon: None,
      manifest: None,
      logo: None,
      logo_dark: None,
      logo_mobile: None,
      logo_wordmark: false,
      og_image: default_og_image(),
      twitter_handle: None,
      submit_case_url: None,
      docs_edit_url_base: None,
      announcement: None,
      hero: HeroSettings::default(),
      features: vec![],
      footer: FooterSettings::default(),
      podcast: PodcastSettings::default(),
      annotations: AnnotationsSettings::default(),
      navigation: vec![],
      auth: AuthSettings::default(),
      modules: BTreeMap::new(),
      moderation: ModerationSettings::default(),
      membership: MembershipSettings::default(),
    }
  }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)] // 测试 setup：Default + 逐字段赋值更易读
mod tests {
  use super::*;

  // ─── S10 load_cached ──────────────────────────────────

  fn minimal_site_json(name: &str) -> String {
    format!(
      r#"{{"site_name":"{}","site_description":"","default_language":"zh","author":"","navigation":[]}}"#,
      name
    )
  }

  /// 同 mtime 下重复读取应命中缓存（返回同一个 Arc）。
  #[test]
  fn load_cached_hits_on_same_mtime() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("site.json");
    std::fs::write(&path, minimal_site_json("A")).expect("write");
    let p = path.to_str().expect("utf8 path");

    let first = SiteConfig::load_cached(p).expect("first load");
    let second = SiteConfig::load_cached(p).expect("second load");
    assert!(std::sync::Arc::ptr_eq(&first, &second), "同 mtime 应返回同一 Arc");
    assert_eq!(first.site_name, "A");
  }

  /// mtime 变化后应自动重读新内容。
  #[test]
  fn load_cached_reloads_on_mtime_change() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("site.json");
    std::fs::write(&path, minimal_site_json("OLD")).expect("write old");
    let p = path.to_str().expect("utf8 path");
    let first = SiteConfig::load_cached(p).expect("first load");
    assert_eq!(first.site_name, "OLD");

    // 写新内容并显式把 mtime 向后拨 2 秒（避免文件系统 mtime 粒度引发 flaky）
    std::fs::write(&path, minimal_site_json("NEW")).expect("write new");
    let f = std::fs::OpenOptions::new().append(true).open(&path).expect("open");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    f.set_modified(later).expect("set mtime");

    let second = SiteConfig::load_cached(p).expect("reload");
    assert_eq!(second.site_name, "NEW", "mtime 变化应重读");
  }

  #[test]
  fn load_cached_missing_file_errors() {
    assert!(SiteConfig::load_cached("/nonexistent/__site__.json").is_err());
  }

  #[test]
  fn active_layout_falls_back_to_classic() {
    let mut cfg = SiteConfig::default();
    cfg.active_layout = String::new();
    assert_eq!(cfg.active_layout_or_default(), "classic");
    cfg.active_layout = "minimal".to_string();
    assert_eq!(cfg.active_layout_or_default(), "minimal");
  }

  #[test]
  fn deserialize_missing_theme_and_layout_uses_defaults() {
    let json = r#"{
            "site_name": "X",
            "site_description": "",
            "default_language": "zh",
            "author": "",
            "navigation": []
        }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("parse");
    assert_eq!(cfg.theme, "ocean");
    assert_eq!(cfg.active_layout, "classic");
  }

  // ─── Phase 4.3 moderation settings ───────────────────────

  #[test]
  fn moderation_defaults_to_disabled_empty() {
    let cfg = SiteConfig::default();
    assert!(!cfg.moderation.enabled);
    assert!(!cfg.moderation.llm_review);
    assert!(cfg.moderation.thresholds.is_none());
    assert!(cfg.moderation.url_blocklist.is_empty());
  }

  #[test]
  fn moderation_back_compat_when_field_missing() {
    // 老 site.json 完全没有 moderation block → 默认 disabled
    let json = r#"{
            "site_name": "X",
            "site_description": "",
            "default_language": "zh",
            "author": "",
            "navigation": []
        }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("parse");
    assert!(!cfg.moderation.enabled);
  }

  /// [L1] 公开 HTML 注入配置必须剔除审核阈值与完整黑名单。
  #[test]
  fn to_public_json_strips_moderation_blocklist_and_thresholds() {
    let mut cfg = SiteConfig::default();
    cfg.site_name = "DemoSite".to_string();
    cfg.moderation.enabled = true;
    cfg.moderation.llm_review = true;
    cfg.moderation.url_blocklist = vec!["secret-spam-domain.example".to_string()];
    cfg.moderation.thresholds =
      Some(ModerationThresholdsConfig { block_above: Some(0.88), flag_above: Some(0.42) });

    let public_json = cfg.to_public_json();
    assert!(public_json.contains("DemoSite"));
    assert!(!public_json.contains("secret-spam-domain.example"));
    let parsed = SiteConfig::from_json(&public_json).expect("valid json");
    assert!(!parsed.moderation.enabled);
    assert!(parsed.moderation.url_blocklist.is_empty());
    assert!(parsed.moderation.thresholds.is_none());
  }

  /// 插件运行时移除前的 site.json 带 `paths` / `plugins_lock`，仍应能读。
  #[test]
  fn legacy_plugin_fields_are_ignored() {
    let json = r#"{
            "site_name": "X",
            "site_description": "",
            "default_language": "zh",
            "author": "",
            "paths": {"plugins": "assets/plugins"},
            "navigation": [],
            "plugins_lock": {"theme_ocean_plugin.wasm": "deadbeef"}
        }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("parse");
    assert_eq!(cfg.site_name, "X");
  }

  #[test]
  fn moderation_parses_full_block() {
    let json = r#"{
            "site_name": "X",
            "site_description": "",
            "default_language": "zh",
            "author": "",
            "navigation": [],
            "moderation": {
                "enabled": true,
                "llm_review": true,
                "thresholds": { "block_above": 0.95, "flag_above": 0.6 }
            }
        }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("parse");
    assert!(cfg.moderation.enabled);
    assert!(cfg.moderation.llm_review);
    let t = cfg.moderation.thresholds.unwrap();
    assert_eq!(t.block_above, Some(0.95));
    assert_eq!(t.flag_above, Some(0.6));
  }

  /// R4 之前的配置用 `plugins` 列 wasm 文件；插件已内置，旧字段被忽略，
  /// LLM 审核需显式 `llm_review: true` 才开启。
  #[test]
  fn legacy_moderation_plugins_list_does_not_enable_llm_review() {
    let json = r#"{"enabled": true, "plugins": ["plugin_moderation_deepseek.wasm"]}"#;
    let m: ModerationSettings = serde_json::from_str(json).expect("parse");
    assert!(m.enabled);
    assert!(!m.llm_review);
  }

  #[test]
  fn llm_failure_defaults_to_review() {
    let m: ModerationSettings = serde_json::from_str(r#"{"enabled": true}"#).expect("parse");
    assert_eq!(m.on_llm_failure, LlmFailureAction::Review);
    let m: ModerationSettings =
      serde_json::from_str(r#"{"on_llm_failure": "reject"}"#).expect("parse");
    assert_eq!(m.on_llm_failure, LlmFailureAction::Reject);
    assert!(serde_json::from_str::<ModerationSettings>(r#"{"on_llm_failure": "allow"}"#).is_err());
  }

  #[test]
  fn branding_hero_footer_and_annotations_helpers() {
    let json = r#"{
      "site_name": "MySite",
      "default_language": "en",
      "favicon": "/images/custom.svg",
      "favicon_16": " /images/favicon-16.png ",
      "favicon_32": "/images/favicon-32.png",
      "apple_touch_icon": "/images/apple-touch-icon.png",
      "manifest": "/images/site.webmanifest",
      "logo": " /images/logo.svg ",
      "logo_dark": " /images/logo-dark.svg ",
      "logo_mobile": "/images/logo-mobile.png",
      "logo_wordmark": true,
      "og_image": "/images/custom-og.png",
      "twitter_handle": "@mysite",
      "submit_case_url": "https://github.com/example/repo/issues/new",
      "hero": {
        "title": "自定义标题",
        "title_en": "Custom Title",
        "subtitle": "自定义副标题",
        "subtitle_en": "Custom Subtitle"
      },
      "footer": {
        "tagline": "自定义页脚口号",
        "tagline_en": "Custom Footer Tagline",
        "copyright": "2026 MySite",
        "icp": "京ICP备12345678号",
        "social": [{ "label": "GitHub", "url": "https://github.com/example" }]
      },
      "annotations": {
        "course": true,
        "doc": false,
        "blog": true
      }
    }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("parse full branding");
    assert_eq!(cfg.site_name_or_default(), "MySite");
    assert_eq!(cfg.default_language_enum(), Language::En);
    assert_eq!(cfg.favicon_or_default(), "/images/custom.svg");
    assert_eq!(cfg.favicon_16_url(), Some("/images/favicon-16.png"));
    assert_eq!(cfg.favicon_32_url(), Some("/images/favicon-32.png"));
    assert_eq!(cfg.apple_touch_icon_url(), Some("/images/apple-touch-icon.png"));
    assert_eq!(cfg.manifest_url(), Some("/images/site.webmanifest"));
    assert_eq!(cfg.logo_url(), Some("/images/logo.svg"));
    assert_eq!(cfg.logo_dark_url(), Some("/images/logo-dark.svg"));
    assert_eq!(cfg.logo_mobile_url(), Some("/images/logo-mobile.png"));
    assert!(cfg.logo_wordmark);
    assert_eq!(cfg.og_image_or_default(), "/images/custom-og.png");
    assert_eq!(cfg.twitter_handle_or_none(), Some("@mysite"));
    assert_eq!(cfg.submit_case_url_or_none(), Some("https://github.com/example/repo/issues/new"));
    assert_eq!(cfg.hero_title(Language::Zh), "自定义标题");
    assert_eq!(cfg.hero_title(Language::En), "Custom Title");
    assert_eq!(cfg.hero_subtitle(Language::Zh), "自定义副标题");
    assert_eq!(cfg.hero_subtitle(Language::En), "Custom Subtitle");
    assert_eq!(cfg.footer_tagline(Language::Zh), "自定义页脚口号");
    assert_eq!(cfg.footer_tagline(Language::En), "Custom Footer Tagline");
    assert_eq!(cfg.footer_copyright(), "2026 MySite");
    assert_eq!(cfg.footer_icp(), Some(("京ICP备12345678号", DEFAULT_ICP_URL)));
    assert_eq!(cfg.footer.social.len(), 1);
    assert!(cfg.annotations.is_enabled("course"));
    assert!(!cfg.annotations.is_enabled("doc"));
    assert!(cfg.annotations.is_enabled("blog"));
    assert!(!cfg.annotations.is_enabled("other"));
  }

  #[test]
  fn empty_optional_branding_falls_back_cleanly() {
    let cfg: SiteConfig = serde_json::from_str("{}").expect("empty object uses defaults");
    assert_eq!(cfg.site_name_or_default(), DEFAULT_SITE_NAME);
    assert_eq!(cfg.default_language_enum(), Language::Zh);
    assert_eq!(cfg.favicon_or_default(), DEFAULT_FAVICON);
    assert_eq!(cfg.favicon_16_url(), None);
    assert_eq!(cfg.favicon_32_url(), None);
    assert_eq!(cfg.apple_touch_icon_url(), None);
    assert_eq!(cfg.manifest_url(), None);
    assert_eq!(cfg.logo_url(), None);
    assert_eq!(cfg.logo_dark_url(), None);
    assert_eq!(cfg.logo_mobile_url(), None);
    assert!(!cfg.logo_wordmark);
    assert_eq!(cfg.og_image_or_default(), DEFAULT_OG_IMAGE);
    assert_eq!(cfg.twitter_handle_or_none(), None);
    assert_eq!(cfg.submit_case_url_or_none(), None);
    assert_eq!(cfg.footer_copyright(), DEFAULT_SITE_NAME);
    assert_eq!(cfg.footer_icp(), None);
    assert!(cfg.annotations.is_enabled("course"));
    assert!(cfg.annotations.is_enabled("doc"));
    assert!(!cfg.annotations.is_enabled("blog"));
    assert_eq!(cfg.docs_edit_url("guide/index.md"), None);
    assert_eq!(cfg.github_repo_url(), None);
    assert!(!SiteConfig::embedded().site_name_or_default().is_empty());
  }

  #[test]
  fn docs_layout_settings_resolve_bilingual_and_urls() {
    let json = r#"{
      "active_layout": "docs",
      "docs_edit_url_base": "https://github.com/dioxuspress/dioxuspress/edit/main/assets/docs/",
      "announcement": {
        "id": "v07",
        "text": "DioxusPress 全新文档模板上线",
        "text_en": "New Docusaurus-style template available",
        "href": "/docs/guide"
      },
      "hero": {
        "badge": "Dioxus 0.7 · 纯 Rust",
        "badge_en": "Dioxus 0.7 · Pure Rust",
        "install_command": "git clone https://github.com/dioxuspress/dioxuspress.git",
        "primary_cta_text": "快速开始",
        "primary_cta_text_en": "Get Started",
        "primary_cta_href": "/docs/guide",
        "secondary_cta_text": "GitHub",
        "secondary_cta_href": "https://github.com/dioxuspress/dioxuspress"
      },
      "features": [
        {
          "icon": "bolt",
          "title": "零数据库静态档位",
          "title_en": "Zero-DB Basic Tier",
          "description": "一条命令启动",
          "description_en": "Run with a single binary"
        }
      ],
      "footer": {
        "social": [{ "label": "GitHub", "url": "https://github.com/dioxuspress/dioxuspress" }],
        "columns": [
          {
            "title": "文档",
            "title_en": "Docs",
            "links": [{ "label": "入门", "label_en": "Intro", "href": "/docs/guide" }]
          }
        ]
      }
    }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("valid docs site.json");
    assert_eq!(cfg.active_layout_or_default(), "docs");
    assert_eq!(
      cfg.docs_edit_url("/guide/index.md").as_deref(),
      Some("https://github.com/dioxuspress/dioxuspress/edit/main/assets/docs/guide/index.md")
    );
    assert_eq!(cfg.github_repo_url(), Some("https://github.com/dioxuspress/dioxuspress"));
    assert_eq!(cfg.hero_badge(Language::Zh), Some("Dioxus 0.7 · 纯 Rust"));
    assert_eq!(cfg.hero_badge(Language::En), Some("Dioxus 0.7 · Pure Rust"));
    assert_eq!(cfg.hero_primary_cta(Language::En), Some(("Get Started", "/docs/guide")));
    assert_eq!(
      cfg.hero_secondary_cta(Language::En),
      Some(("GitHub", "https://github.com/dioxuspress/dioxuspress"))
    );
    let ann = cfg.announcement.as_ref().expect("announcement");
    assert_eq!(ann.storage_key(), "dp_ann_v07");
    assert_eq!(ann.text_for(Language::En), Some("New Docusaurus-style template available"));
    assert_eq!(cfg.features[0].title_for(Language::En), "Zero-DB Basic Tier");
    assert_eq!(cfg.footer.columns[0].title_for(Language::En), "Docs");
    assert_eq!(cfg.footer.columns[0].links[0].label_for(Language::En), "Intro");
  }

  /// 生成官方 `assets/schemas/site.schema.json`，补充 `$id`、`$schema` 自引用字段及动态枚举约束。
  fn build_site_schema_json() -> String {
    let mut root = serde_json::to_value(schemars::schema_for!(SiteConfig)).expect("schema to json");
    let obj = root.as_object_mut().expect("schema root object");
    obj.insert("$id".to_string(), serde_json::json!(SITE_SCHEMA_URL));

    if let Some(props) = obj.get_mut("properties").and_then(|v| v.as_object_mut()) {
      props.insert(
        "$schema".to_string(),
        serde_json::json!({
          "type": "string",
          "description": "JSON Schema URI（用于 VS Code / Zed 等编辑器的字段悬停说明与自动补全）。"
        }),
      );
      if let Some(layout_prop) = props.get_mut("active_layout").and_then(|v| v.as_object_mut()) {
        layout_prop.insert("enum".to_string(), serde_json::json!(["classic", "docs", "minimal"]));
      }
      if let Some(lang_prop) = props.get_mut("default_language").and_then(|v| v.as_object_mut()) {
        lang_prop.insert("enum".to_string(), serde_json::json!(["zh", "en"]));
      }
      let theme_ids: Vec<&str> = crate::engines::theme::THEMES.iter().map(|t| t.id).collect();
      if let Some(theme_prop) = props.get_mut("theme").and_then(|v| v.as_object_mut()) {
        theme_prop.insert("enum".to_string(), serde_json::json!(theme_ids));
      }
      if let Some(avail_items) = props
        .get_mut("available_themes")
        .and_then(|v| v.get_mut("items"))
        .and_then(|i| i.as_object_mut())
      {
        avail_items.insert("enum".to_string(), serde_json::json!(theme_ids));
      }
    }

    // 为 AuthSettings.providers 数组元素注入内置登录通道枚举（含 "email" 与 OAuth Providers）
    let mut provider_ids: Vec<&str> = vec![crate::auth::EMAIL_PROVIDER_ID];
    provider_ids.extend(crate::auth::Provider::ALL.into_iter().map(|p| p.id()));
    for defs_key in ["$defs", "definitions"] {
      if let Some(items) = obj
        .get_mut(defs_key)
        .and_then(|d| d.get_mut("AuthSettings"))
        .and_then(|a| a.get_mut("properties"))
        .and_then(|p| p.get_mut("providers"))
        .and_then(|pr| pr.get_mut("items"))
        .and_then(|i| i.as_object_mut())
      {
        items.insert("enum".to_string(), serde_json::json!(provider_ids));
      }
      if let Some(mode) = obj
        .get_mut(defs_key)
        .and_then(|d| d.get_mut("MembershipPlan"))
        .and_then(|m| m.get_mut("properties"))
        .and_then(|p| p.get_mut("billing_mode"))
        .and_then(|b| b.as_object_mut())
      {
        mode.insert("enum".to_string(), serde_json::json!(["one_time", "recurring"]));
      }
    }

    let mut out = serde_json::to_string_pretty(&root).expect("pretty schema");
    out.push('\n');
    out
  }

  /// 守卫测试：保证 `assets/schemas/site.schema.json` 与 `SiteConfig` Rust 定义严格一致。
  /// 修改 `SiteConfig` 字段或注释后，运行 `UPDATE_SCHEMA=1 cargo test -p app-core` 自动更新。
  #[test]
  fn site_schema_json_is_up_to_date() {
    let schema_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("../../assets/schemas/site.schema.json");
    let generated = build_site_schema_json();

    if std::env::var("UPDATE_SCHEMA").as_deref() == Ok("1") {
      if let Some(parent) = schema_path.parent() {
        std::fs::create_dir_all(parent).expect("create schemas dir");
      }
      std::fs::write(&schema_path, &generated).expect("write site.schema.json");
    }

    let on_disk = std::fs::read_to_string(&schema_path).unwrap_or_else(|e| {
      panic!(
        "无法读取 {} ({e})；请运行 `UPDATE_SCHEMA=1 cargo test -p app-core` 生成",
        schema_path.display()
      )
    });
    assert_eq!(
      on_disk, generated,
      "assets/schemas/site.schema.json 与 SiteConfig 定义不一致，请运行 `UPDATE_SCHEMA=1 cargo test -p app-core` 同步"
    );

    // 确认带 "$schema" 的官方 assets/site.json 可正常解析
    let embedded = SiteConfig::embedded();
    assert_eq!(embedded.site_name_or_default(), "DioxusPress");

    // 反向守卫：确认 KNOWN_ROOT_KEYS 与 SiteConfig 的 JSON Schema 顶层属性集合完全一致，防止新增字段漏加白名单
    let schema_val: serde_json::Value = serde_json::from_str(&generated).expect("parse schema");
    let schema_props =
      schema_val.get("properties").and_then(|p| p.as_object()).expect("schema properties");
    let mut expected_keys: Vec<&str> = schema_props.keys().map(String::as_str).collect();
    expected_keys.sort_unstable();
    let mut actual_keys: Vec<&str> = KNOWN_ROOT_KEYS.to_vec();
    actual_keys.sort_unstable();
    assert_eq!(actual_keys, expected_keys, "KNOWN_ROOT_KEYS 必须与 SiteConfig Schema 顶层字段同步");
  }

  #[test]
  fn official_install_command_matches_both_quickstarts() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let raw = std::fs::read_to_string(assets.join("site.json")).unwrap();
    let site: SiteConfig = serde_json::from_str(&raw).unwrap();
    let command = site.hero_install_command().expect("official homepage command");
    for name in ["index.md", "index.en.md"] {
      let guide = std::fs::read_to_string(assets.join("docs/guide/quickstart").join(name)).unwrap();
      assert!(guide.contains(&format!("```bash\n{command}\n```")), "{name}");
    }
  }

  #[test]
  fn official_site_json_passes_diagnostics_with_zero_warnings() {
    let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let raw = std::fs::read_to_string(assets_dir.join("site.json")).expect("read site.json");
    let diags = diagnose_site_json(&raw, Some(&assets_dir), None);
    assert!(diags.is_empty(), "官方 assets/site.json 不应产生体检告警: {diags:#?}");
  }

  #[test]
  fn starter_template_site_configs_deserialize_and_pass_diagnostics() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let assets_dir = repo_root.join("assets");
    for preset in ["docs", "blog", "community", "portal"] {
      let tpl_dir = repo_root.join("templates").join(preset);
      let raw = std::fs::read_to_string(tpl_dir.join("site.json"))
        .unwrap_or_else(|e| panic!("读取 templates/{preset}/site.json 失败: {e}"));
      let cfg: SiteConfig = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("反序列化 templates/{preset}/site.json 失败: {e}"));
      assert!(!cfg.site_name.trim().is_empty());
      let diags = diagnose_site_json(&raw, Some(&assets_dir), Some(&tpl_dir));
      assert!(diags.is_empty(), "templates/{preset}/site.json 不应产生体检告警: {diags:#?}");
    }
  }

  #[test]
  fn diagnose_site_json_catches_typos_invalid_enums_and_missing_assets() {
    let assets_tmp = tempfile::tempdir().expect("assets tmp");
    let content_tmp = tempfile::tempdir().expect("content tmp");
    std::fs::create_dir_all(assets_tmp.path().join("images")).expect("mkdir assets/images");
    std::fs::create_dir_all(content_tmp.path().join("images")).expect("mkdir content/images");
    std::fs::write(assets_tmp.path().join("images/favicon.ico"), b"ico").expect("write favicon");
    std::fs::write(content_tmp.path().join("images/override-logo.png"), b"png")
      .expect("write content logo");

    let raw = r#"{
      "$schema": "https://dioxuspress.dev/schemas/site.schema.json",
      "layout": "docs",
      "active_layout": "docusaurus",
      "default_language": "fr",
      "theme": "neon",
      "available_themes": ["ocean", "cyberpunk"],
      "favicon": "/images/favicon.ico",
      "logo": "/images/override-logo.png",
      "og_image": "/images/missing-og.jpg",
      "hero": { "titel": "拼写错误" },
      "modules": { "blog": { "enable": false } },
      "auth": { "enabled": true, "providers": ["email", "github", "gitlab"] }
    }"#;

    let diags = diagnose_site_json(raw, Some(assets_tmp.path()), Some(content_tmp.path()));
    let fields: Vec<&str> = diags.iter().map(|d| d.field.as_str()).collect();
    assert!(fields.contains(&"layout"), "{diags:#?}");
    assert!(fields.contains(&"hero.titel"), "{diags:#?}");
    assert!(fields.contains(&"modules.blog.enable"), "{diags:#?}");
    assert!(fields.contains(&"active_layout"), "{diags:#?}");
    assert!(fields.contains(&"default_language"), "{diags:#?}");
    assert!(fields.contains(&"theme"), "{diags:#?}");
    assert!(fields.contains(&"available_themes"), "{diags:#?}");
    assert!(fields.contains(&"auth.providers"), "{diags:#?}");
    assert_eq!(
      diags.iter().filter(|d| d.field == "auth.providers").count(),
      1,
      "only gitlab should warn; email and github are built-in: {diags:#?}"
    );
    assert!(fields.contains(&"og_image"), "{diags:#?}");
    // favicon 在 assets/images 命中、logo 在 content/images 命中，均不应报警
    assert!(!fields.contains(&"favicon"), "{diags:#?}");
    assert!(!fields.contains(&"logo"), "{diags:#?}");
  }

  #[test]
  fn sibling_same_tab_nav_item_propagates_current_language() {
    let sibling = NavItem {
      key: "nav.components".to_string(),
      route: "https://dxui.dev/".to_string(),
      new_tab: Some(false),
    };
    assert!(!sibling.opens_in_new_tab());
    assert_eq!(sibling.resolved_href(Language::Zh), "https://dxui.dev/?lang=zh");
    assert_eq!(sibling.resolved_href(Language::En), "https://dxui.dev/?lang=en");

    let with_query_and_hash = NavItem {
      key: "nav.components".to_string(),
      route: "https://dxui.dev/?from=docs#button".to_string(),
      new_tab: Some(false),
    };
    assert_eq!(
      with_query_and_hash.resolved_href(Language::En),
      "https://dxui.dev/?from=docs&lang=en#button"
    );

    let preset_lang = NavItem {
      key: "nav.components".to_string(),
      route: "https://dxui.dev/?lang=zh".to_string(),
      new_tab: Some(false),
    };
    assert_eq!(preset_lang.resolved_href(Language::En), "https://dxui.dev/?lang=zh");

    let external_new_tab = NavItem {
      key: "nav.github".to_string(),
      route: "https://github.com/dioxuspress/dioxuspress".to_string(),
      new_tab: None,
    };
    assert!(external_new_tab.opens_in_new_tab());
    assert_eq!(
      external_new_tab.resolved_href(Language::En),
      "https://github.com/dioxuspress/dioxuspress"
    );
  }

  #[test]
  fn podcast_platforms_validate_https_urls_and_bilingual_labels() {
    let json = r#"{
      "podcast": {
        "platforms": [
          {
            "label": "Apple Podcasts",
            "url": " https://podcasts.apple.com/podcast/id6852631433 "
          },
          {
            "label": "小宇宙",
            "label_en": "Xiaoyuzhou",
            "url": "https://www.xiaoyuzhoufm.com/podcast/123"
          },
          {
            "label": "Bad Scheme",
            "url": "javascript:alert(1)"
          },
          {
            "label": "Insecure",
            "url": "http://example.com/show"
          },
          {
            "label": "   ",
            "url": "https://example.com/empty-label"
          }
        ]
      }
    }"#;
    let cfg: SiteConfig = serde_json::from_str(json).expect("valid podcast config");
    let valid = cfg.podcast.valid_platforms();
    assert_eq!(valid.len(), 2);
    assert_eq!(valid[0].label_for(Language::Zh), "Apple Podcasts");
    assert_eq!(valid[0].label_for(Language::En), "Apple Podcasts");
    assert_eq!(valid[0].safe_url(), Some("https://podcasts.apple.com/podcast/id6852631433"));
    assert_eq!(valid[1].label_for(Language::Zh), "小宇宙");
    assert_eq!(valid[1].label_for(Language::En), "Xiaoyuzhou");
    assert_eq!(valid[1].safe_url(), Some("https://www.xiaoyuzhoufm.com/podcast/123"));

    let diags = diagnose_site_json(json, None, None);
    let fields: Vec<&str> = diags.iter().map(|d| d.field.as_str()).collect();
    assert!(fields.contains(&"podcast.platforms[2].url"), "{diags:#?}");
    assert!(fields.contains(&"podcast.platforms[3].url"), "{diags:#?}");
    assert!(fields.contains(&"podcast.platforms[4].label"), "{diags:#?}");
    assert!(!fields.contains(&"podcast.platforms[0].url"), "{diags:#?}");
    assert!(!fields.contains(&"podcast.platforms[1].url"), "{diags:#?}");
  }

  #[test]
  fn diagnose_site_json_catches_podcast_typos() {
    let raw = r#"{
      "podcast": {
        "platform": [],
        "platforms": [{ "label": "Apple Podcasts", "href": "https://podcasts.apple.com/podcast/id1", "url": "https://podcasts.apple.com/podcast/id1" }]
      }
    }"#;
    let diags = diagnose_site_json(raw, None, None);
    let fields: Vec<&str> = diags.iter().map(|d| d.field.as_str()).collect();
    assert!(fields.contains(&"podcast.platform"), "{diags:#?}");
    assert!(fields.contains(&"podcast.platforms[0].href"), "{diags:#?}");
  }

  #[test]
  fn footer_support_email_and_legal_links_validate_cleanly_and_flag_unsafe_entries() {
    let valid_json = r#"{
      "footer": {
        "support_email": " support@example.com ",
        "legal_links": [
          { "label": "价格方案", "label_en": "Pricing", "href": "/pricing" },
          { "label": "服务条款与退款", "label_en": "Terms & Refunds", "href": "/terms" },
          { "label": "隐私政策", "label_en": "Privacy", "href": "/privacy" },
          { "label": "状态页", "label_en": "Status", "href": "https://status.example.com" }
        ]
      }
    }"#;
    let cfg: SiteConfig = serde_json::from_str(valid_json).expect("valid footer config");
    assert_eq!(cfg.footer_support_email(), Some("support@example.com"));
    let links = cfg.footer.valid_legal_links();
    assert_eq!(links.len(), 4);
    assert_eq!(links[0].label_for(Language::Zh), "价格方案");
    assert_eq!(links[0].label_for(Language::En), "Pricing");
    assert_eq!(links[0].safe_href(), Some("/pricing"));
    assert_eq!(links[3].safe_href(), Some("https://status.example.com"));
    assert!(diagnose_site_json(valid_json, None, None).is_empty());

    // Red path: malformed email + javascript:/protocol-relative/empty legal links must be rejected and flagged.
    let invalid_json = r#"{
      "footer": {
        "support_email": "not-an-email",
        "legal_links": [
          { "label": "XSS", "href": "javascript:alert(1)" },
          { "label": "OpenRedirect", "href": "//evil.example/phish" },
          { "label": "   ", "href": "/privacy" },
          { "label": "Valid", "href": "/terms" }
        ]
      }
    }"#;
    let invalid_cfg: SiteConfig = serde_json::from_str(invalid_json).expect("parse invalid footer");
    assert_eq!(invalid_cfg.footer_support_email(), None);
    let safe_only = invalid_cfg.footer.valid_legal_links();
    assert_eq!(safe_only.len(), 1);
    assert_eq!(safe_only[0].safe_href(), Some("/terms"));

    let diags = diagnose_site_json(invalid_json, None, None);
    let fields: Vec<&str> = diags.iter().map(|d| d.field.as_str()).collect();
    assert!(fields.contains(&"footer.support_email"), "{diags:#?}");
    assert!(fields.contains(&"footer.legal_links[0].href"), "{diags:#?}");
    assert!(fields.contains(&"footer.legal_links[1].href"), "{diags:#?}");
    assert!(fields.contains(&"footer.legal_links[2].label"), "{diags:#?}");
    assert!(!fields.contains(&"footer.legal_links[3].href"), "{diags:#?}");
  }

  #[test]
  fn membership_settings_validate_one_time_and_recurring_plans_and_flag_errors() {
    let valid_json = r#"{
      "membership": {
        "enabled": true,
        "plans": [
          {
            "id": "pro-yearly",
            "name": "Pro 年度会员",
            "name_en": "Pro Yearly",
            "description": "解锁全部 Pro 课程",
            "description_en": "Unlock all Pro courses",
            "billing_mode": "one_time",
            "duration_days": 365,
            "price": 19900,
            "currency": "CNY",
            "price_usd": 2900,
            "creem_product_id": "prod_year_pass",
            "features": ["全部 Pro 课程"],
            "features_en": ["All Pro courses"],
            "badge": "最受欢迎",
            "badge_en": "Best Value",
            "highlight": true
          },
          {
            "id": "pro-monthly-sub",
            "name": "Pro 月度自动续费",
            "name_en": "Pro Monthly",
            "billing_mode": "recurring",
            "duration_days": 30,
            "price": 0,
            "currency": "CNY",
            "price_usd": 900,
            "creem_product_id": "prod_monthly_sub"
          }
        ]
      }
    }"#;
    let cfg: SiteConfig = serde_json::from_str(valid_json).expect("valid membership config");
    assert!(diagnose_site_json(valid_json, None, None).is_empty());
    let valid = cfg.membership.valid_plans();
    assert_eq!(valid.len(), 2);
    assert_eq!(valid[0].name_for(Language::En), "Pro Yearly");
    assert_eq!(valid[0].badge_for(Language::En), Some("Best Value"));
    assert_eq!(valid[0].cny_price_cents(), Some(19_900));
    assert_eq!(valid[0].usd_price_cents(), Some(2900));
    assert!(valid[0].is_one_time());
    assert!(valid[1].is_recurring());
    assert_eq!(valid[1].cny_price_cents(), None);
    assert_eq!(valid[1].usd_price_cents(), Some(900));
    assert_eq!(
      cfg.membership.find_plan_by_creem_product("prod_monthly_sub").map(|p| p.id.as_str()),
      Some("pro-monthly-sub")
    );

    // Default / disabled returns empty valid_plans while find_plan_any still resolves historical plans
    let mut disabled = cfg.clone();
    disabled.membership.enabled = false;
    assert!(disabled.membership.valid_plans().is_empty());
    assert!(disabled.membership.find_plan("pro-yearly").is_none());
    assert!(disabled.membership.find_plan_any("pro-yearly").is_some());

    // Red controls: bad slug, duplicate id, missing creem_product_id on recurring, invalid duration, negative price, unknown keys
    let invalid_json = r#"{
      "membership": {
        "enabled": true,
        "unknown_top": 1,
        "plans": [
          { "id": "../bad", "name": "Bad Slug", "duration_days": 30, "price": 100 },
          { "id": "dup", "name": "First", "duration_days": 30, "price": 100 },
          { "id": "dup", "name": "Second", "duration_days": 30, "price": 200 },
          { "id": "bad-sub", "name": "Missing Product", "billing_mode": "recurring", "price_usd": 900 },
          { "id": "bad-sub-usd", "name": "Missing USD", "billing_mode": "recurring", "price": 9900, "creem_product_id": "prod_1" },
          { "id": "bad-days", "name": "Zero Days", "billing_mode": "one_time", "duration_days": 0, "price": 100 },
          { "id": "bad-mode", "name": "Unknown Mode", "billing_mode": "weekly", "duration_days": 7, "price": 100, "extra_field": true },
          { "id": "neg-price", "name": "Negative", "billing_mode": "one_time", "duration_days": 30, "price": -10 }
        ]
      }
    }"#;
    let invalid_cfg: SiteConfig = serde_json::from_str(invalid_json).expect("parse invalid");
    // Only the first "dup" survives filtering
    assert_eq!(invalid_cfg.membership.valid_plans().len(), 1);
    assert_eq!(invalid_cfg.membership.valid_plans()[0].name, "First");

    let diags = diagnose_site_json(invalid_json, None, None);
    let fields: Vec<&str> = diags.iter().map(|d| d.field.as_str()).collect();
    assert!(fields.contains(&"membership.unknown_top"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[0].id"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[2].id"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[3].creem_product_id"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[4].price_usd"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[5].duration_days"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[6].billing_mode"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[6].extra_field"), "{diags:#?}");
    assert!(fields.contains(&"membership.plans[7].price"), "{diags:#?}");
  }
}
