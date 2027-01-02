use crate::server::{
  get_annotations_config, get_course, get_last_lesson, get_lesson, get_progress, list_annotations,
  list_courses, list_my_annotations, mark_lesson_complete, Annotation, AnnotationsConfig, Chapter,
  CodeFile, Course, CourseSummary, DownloadFile, Lesson, LessonKind, LessonLink, LessonProgress,
  LessonSummary, MediaRef,
};
use dioxus::prelude::*;
use dioxus_shadcn::{
  button_class, card_class, Badge, BadgeSize, BadgeStyle, BadgeVariant, Button, ButtonSize,
  ButtonVariant, Collapsible, CollapsibleContent, CollapsibleTrigger, Dialog, DialogClose,
  DialogContent, DialogOverlay, DialogTitle, Progress, Spinner, SpinnerSize, TreeItem, UiDensity,
};
use widgets::Markdown;

use app_core::i18n::{t, Language};

use crate::pricing::{use_region, Pricing, Region};

/// 当前语言（缺省 Zh）。O11：课程列表 / 详情 / 目录文案随语言切换。
fn current_lang() -> Language {
  try_consume_context::<Signal<Language>>().map(|s| s()).unwrap_or_default()
}

// ============================================================
// Local layout helpers (本模块自用，不污染上层组件树)
// ============================================================

#[component]
fn LocalContainer(children: Element) -> Element {
  rsx! { div { class: "mx-auto max-w-7xl px-4 sm:px-6 lg:px-8", {children} } }
}

#[component]
fn LocalSectionTitle(title: String, subtitle: Option<String>) -> Element {
  rsx! {
      div { class: "text-center mb-10",
          h1 { class: "text-3xl font-bold tracking-tight text-[var(--color-text)] sm:text-4xl",
              "{title}" }
          if let Some(s) = subtitle {
              p { class: "mt-4 text-lg leading-8 text-[var(--color-text-muted)]", "{s}" }
          }
      }
  }
}

// ============================================================
// /courses  Index Page
// ============================================================

/// 课程列表页：卡片网格。
/// 重构 B4：课程列表改由 `CoursesList` 用 use_server_future 服务端预取（随 SSR HTML 下发）。
#[component]
pub fn CoursesIndexPage() -> Element {
  let lang = current_lang();
  rsx! {
      widgets::PageMeta {
          title: t(lang, "course.title"),
          description: t(lang, "course.subtitle"),
          path: "/course".to_string(),
      }
      section { class: "py-12 min-h-screen bg-[var(--color-bg)] transition-colors duration-300",
          LocalContainer {
              LocalSectionTitle {
                  title: t(lang, "course.title"),
                  subtitle: Some(t(lang, "course.subtitle"))
              }

              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  CoursesList {}
              }
          }
      }
  }
}

#[component]
fn CoursesList() -> Element {
  let courses_res = use_server_future(|| async move { list_courses().await.unwrap_or_default() })?;
  let list = courses_res().unwrap_or_default();

  if list.is_empty() {
    rsx! {
        div { class: "text-center text-slate-500 py-20", "{t(current_lang(), \"course.empty\")}" }
    }
  } else {
    rsx! {
        div { class: "grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6 mt-8",
            for course in list.iter() {
                CourseCard { course: course.clone() }
            }
        }
    }
  }
}

/// Public price/tier badge for a course card: `"Pro"` for `pro` tier, regional list price
/// for `paid` courses with a positive price, and `None` for free courses.
pub fn course_card_price_badge(course: &CourseSummary, region: Region) -> Option<String> {
  if course.access_tier == "pro" {
    Some("Pro".to_string())
  } else if course.access_tier == "paid"
    && (course.price > 0 || course.price_usd.is_some_and(|u| u > 0))
  {
    Some(course.pricing().list_price(region).label())
  } else {
    None
  }
}

#[component]
fn CourseCard(course: CourseSummary) -> Element {
  let price_badge = course_card_price_badge(&course, use_region());
  let CourseSummary {
    slug,
    title,
    description,
    cover,
    tags,
    level,
    chapter_count,
    lesson_count,
    ..
  } = course;
  let href = format!("/course/{slug}");
  let lang = current_lang();
  rsx! {
      a {
          href: "{href}",
          class: card_class("group block rounded-2xl hover:border-primary/50 hover:shadow-lg transition-all overflow-hidden"),
          // 封面
          div { class: "aspect-video w-full bg-slate-200 dark:bg-slate-800 overflow-hidden",
              if let Some(ref c) = cover {
                  img {
                      src: "{c}",
                      class: "w-full h-full object-cover group-hover:scale-105 transition-transform duration-500",
                      alt: "{title}",
                  }
              } else {
                  div { class: "w-full h-full flex items-center justify-center text-slate-400",
                      span { class: "text-5xl", "📚" }
                  }
              }
          }
          // 内容
          div { class: "p-6",
              if level.is_some() || price_badge.is_some() {
                  div { class: "flex items-center justify-between gap-2 mb-2",
                      if let Some(ref lv) = level {
                          span { class: "inline-block text-[10px] font-bold uppercase tracking-widest text-primary",
                              "{lv}"
                          }
                      }
                      if let Some(ref price_label) = price_badge {
                          Badge {
                              variant: BadgeVariant::Default,
                              style: BadgeStyle::Soft,
                              class: "ml-auto rounded-full font-semibold",
                              "{price_label}"
                          }
                      }
                  }
              }
              h3 { class: "text-lg font-bold text-slate-900 dark:text-white group-hover:text-primary transition-colors mb-2 line-clamp-2",
                  "{title}"
              }
              if !description.is_empty() {
                  p { class: "text-sm text-slate-600 dark:text-slate-400 mb-4 line-clamp-2",
                      "{description}"
                  }
              }
              div { class: "flex items-center gap-3 text-xs text-slate-500 dark:text-slate-400",
                  span { "{chapter_count} {t(lang, \"course.chapters\")}" }
                  span { "·" }
                  span { "{lesson_count} {t(lang, \"course.lessons\")}" }
              }
              if !tags.is_empty() {
                  div { class: "mt-3 flex flex-wrap gap-1.5",
                      for tag in tags.iter() {
                          Badge { variant: BadgeVariant::Secondary, class: "rounded-full font-normal", "#{tag}" }
                      }
                  }
              }
          }
      }
  }
}

// ============================================================
// /courses/:slug  Detail Page
// ============================================================

/// 重构 B4：课程详情页拆为 SuspenseBoundary 外壳 + `CourseDetailLoaded`；课程元数据
/// （get_course）由 use_server_future 服务端预取（SEO），进度 / 上次学习位置是每用户
/// DB 数据，保留客户端 use_resource。
#[component]
pub fn CourseDetailPage(slug: String) -> Element {
  rsx! {
      section { class: "py-12 min-h-screen bg-[var(--color-bg)] transition-colors duration-300",
          LocalContainer {
              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  CourseDetailLoaded { slug: slug.clone() }
              }
          }
      }
  }
}

#[component]
fn CourseDetailLoaded(slug: String) -> Element {
  // 课程元数据：use_server_future 服务端预取，随 slug 变化重取。
  let course_res =
    use_server_future(use_reactive!(|slug| async move { get_course(slug).await.ok().flatten() }))?;

  // 进度 / 上次学习位置：每用户 DB 数据（非 SEO），保留客户端 use_resource。
  let slug_for_progress = slug.clone();
  let progress_res = use_resource(move || {
    let s = slug_for_progress.clone();
    async move { get_progress(s).await.unwrap_or_default() }
  });
  let progress = progress_res.read().as_ref().cloned().unwrap_or_default();

  let slug_for_last = slug.clone();
  let last_res = use_resource(move || {
    let s = slug_for_last.clone();
    async move { get_last_lesson(s).await.ok().flatten() }
  });
  let last = last_res.read().as_ref().cloned().flatten();

  match course_res() {
    Some(Some(c)) => {
      rsx! {
          widgets::PageMetaTags {
              title: c.title.clone(),
              description: c.description.clone(),
              path: format!("/course/{}", slug),
              schema: c.schema(),
          }
          CourseDetailBody { course: c, progress: progress.clone(), last: last.clone() }
      }
    }
    _ => rsx! {
        widgets::NotFound { message: t(current_lang(), "course.not_found") }
        div { class: "text-center",
            p { class: "text-slate-500", "{t(current_lang(), \"course.not_found_detail\")}" }
            Link { to: "/course",
                class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "mt-6"),
                "{t(current_lang(), \"course.back\")}"
            }
        }
    },
  }
}

/// 进度查找表：`<chapter>/<lesson>` 是否已完成
fn lesson_completed(progress: &[LessonProgress], chapter: &str, lesson: &str) -> bool {
  let path = format!("{}/{}", chapter, lesson);
  progress.iter().any(|p| p.completed && p.lesson_path == path)
}

#[component]
fn CourseDetailBody(
  course: Course,
  progress: Vec<LessonProgress>,
  last: Option<String>,
) -> Element {
  let total_lessons: usize = course.chapters.iter().map(|ch| ch.lessons.len()).sum();
  let completed_lessons: usize = course
    .chapters
    .iter()
    .map(|ch| ch.lessons.iter().filter(|l| lesson_completed(&progress, &ch.slug, &l.slug)).count())
    .sum();
  let percent = (completed_lessons * 100).checked_div(total_lessons).unwrap_or(0);
  let has_last = last.is_some();
  let continue_link = match &last {
    Some(p) => Some(format!("/course/{}/{}", course.slug, p)),
    None => first_lesson_link(&course),
  };
  let lang = current_lang();
  let continue_label = t(lang, if has_last { "course.continue" } else { "course.start" });
  // 付费/Pro 课程：同时核验单课权益与有效 Pro 会员状态，决定是否隐藏购买栏与锁图标。
  let owned_res =
    use_resource(|| async move { crate::server::list_my_entitlements().await.unwrap_or_default() });
  let mem_res = use_resource(|| async move { crate::server::my_membership().await.ok().flatten() });
  let owned = owned_res.read().clone().unwrap_or_default().iter().any(|s| s == &course.slug);
  let is_pro = mem_res.read().clone().flatten().is_some_and(|m| m.active);
  let unlocked_by_pro = course.access_tier == "pro" && is_pro && !owned;
  let has_access = owned || unlocked_by_pro;
  let show_locks = course.is_paid() && !has_access;
  let price_label = course.pricing().list_price(use_region()).label();
  let has_membership_plans =
    !app_core::settings::SiteConfig::active().membership.valid_plans().is_empty();
  let course_return_path = format!("/course/{}", course.slug);
  rsx! {
      CheckoutReturnEntry {}
      // Hero
      div { class: "grid grid-cols-1 lg:grid-cols-3 gap-8 mb-12",
          // 封面
          div { class: "lg:col-span-1",
              div { class: "aspect-video w-full rounded-2xl overflow-hidden bg-slate-200 dark:bg-slate-800 shadow-xl",
                  if let Some(ref c) = course.cover {
                      img { src: "{c}", class: "w-full h-full object-cover", alt: "{course.title}" }
                  } else {
                      div { class: "w-full h-full flex items-center justify-center text-slate-400",
                          span { class: "text-7xl", "📚" }
                      }
                  }
              }
          }
          // 信息
          div { class: "lg:col-span-2 flex flex-col justify-center",
              if let Some(ref lv) = course.level {
                  span { class: "inline-block text-[10px] font-bold uppercase tracking-widest text-primary mb-3",
                      "{lv}"
                  }
              }
              h1 { class: "text-3xl md:text-4xl font-extrabold text-slate-900 dark:text-white mb-4",
                  "{course.title}"
              }
              if !course.description.is_empty() {
                  p { class: "text-base md:text-lg text-slate-600 dark:text-slate-400 mb-6 leading-relaxed",
                      "{course.description}"
                  }
              }
              div { class: "flex items-center gap-3 text-sm text-slate-500 dark:text-slate-400",
                  span { class: "font-medium text-slate-700 dark:text-slate-300",
                      "{course.chapters.len()} {t(lang, \"course.chapters\")}"
                  }
                  span { "·" }
                  span { class: "font-medium text-slate-700 dark:text-slate-300",
                      "{total_lessons} {t(lang, \"course.lessons\")}"
                  }
              }
              if !course.tags.is_empty() {
                  div { class: "mt-4 flex flex-wrap gap-2",
                      for tag in course.tags.iter() {
                          Badge { variant: BadgeVariant::Secondary, class: "rounded-full px-2.5 py-1 font-normal", "#{tag}" }
                      }
                  }
              }
              // 付费 / Pro 课程购买入口
              if course.is_paid() {
                  if has_access {
                      Badge {
                          variant: BadgeVariant::Success,
                          style: BadgeStyle::Soft,
                          class: "mt-6 w-fit gap-2 rounded-lg px-4 py-2 text-sm font-medium",
                          if unlocked_by_pro {
                              "✓ {t(lang, \"pay.pro_unlocked\")}"
                          } else {
                              "✓ {t(lang, \"course.owned\")}"
                          }
                      }
                  } else if course.access_tier == "pro" {
                      div { class: "mt-6 flex flex-wrap items-center gap-3",
                          if has_membership_plans {
                              Link {
                                  to: "/pricing",
                                  class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "px-6 font-semibold"),
                                  "{t(lang, \"pay.membership.unlock_pro_cta\")}"
                              }
                          }
                          if course.price > 0 || course.price_usd.is_some_and(|u| u > 0) {
                              span { class: "text-xl font-extrabold text-primary", "{price_label}" }
                              PurchaseEntry {
                                  course_slug: course.slug.clone(),
                                  pricing: course.pricing(),
                                  return_path: Some(course_return_path.clone()),
                              }
                          } else if !has_membership_plans {
                              span { class: "inline-flex items-center rounded-md bg-slate-100 dark:bg-slate-800 px-4 py-2.5 text-sm font-medium text-slate-500 dark:text-slate-400",
                                  "{t(lang, \"pay.paywall.pro_hint\")}"
                              }
                          }
                      }
                  } else {
                      div { class: "mt-6 flex items-center gap-4",
                          span { class: "text-2xl font-extrabold text-primary", "{price_label}" }
                          PurchaseEntry {
                              course_slug: course.slug.clone(),
                              pricing: course.pricing(),
                              return_path: Some(course_return_path.clone()),
                          }
                      }
                  }
              }
              // 进度条
              if total_lessons > 0 {
                  div { class: "mt-6 max-w-md",
                      div { class: "flex items-center justify-between text-xs text-slate-500 dark:text-slate-400 mb-1",
                          span { "{t(lang, \"course.progress\")}" }
                          span { "{completed_lessons}/{total_lessons} · {percent}%" }
                      }
                      Progress { value: percent as f32, class: "h-2 bg-border", "aria-label": t(lang, "course.progress") }
                  }
              }
              // 继续学习按钮
              if let Some(href) = continue_link {
                  Link { to: href,
                      class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "mt-8 w-fit gap-2 px-5"),
                      "{continue_label}"
                      span { "→" }
                  }
              }
          }
      }

      // 章节手风琴
      h2 { class: "text-2xl font-bold text-slate-900 dark:text-white mb-6", "{t(lang, \"course.outline\")}" }
      div { class: "space-y-4",
          for chapter in course.chapters.iter() {
              ChapterAccordion {
                  course_slug: course.slug.clone(),
                  chapter: chapter.clone(),
                  progress: progress.clone(),
                  course_paid: show_locks,
              }
          }
      }
  }
}

fn first_lesson_link(c: &Course) -> Option<String> {
  let ch = c.chapters.first()?;
  let l = ch.lessons.first()?;
  Some(format!("/course/{}/{}/{}", c.slug, ch.slug, l.slug))
}

#[component]
fn ChapterAccordion(
  course_slug: String,
  chapter: Chapter,
  progress: Vec<LessonProgress>,
  course_paid: bool,
) -> Element {
  let lesson_count = chapter.lessons.len();
  let lang = current_lang();

  rsx! {
      Collapsible {
          default_open: true,
          class: "gap-0 rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/40 overflow-hidden",
          CollapsibleTrigger {
              class: "group w-full rounded-none px-5 py-4 text-left hover:bg-slate-50 hover:text-foreground dark:hover:bg-slate-900/60",
              div { class: "flex items-center gap-3",
                  span { class: "text-xs font-bold uppercase tracking-wider text-slate-400 dark:text-slate-500",
                      "Ch.{chapter.order}"
                  }
                  h3 { class: "text-base font-semibold text-slate-900 dark:text-white",
                      "{chapter.title}"
                  }
                  span { class: "text-xs font-normal text-slate-400 dark:text-slate-500",
                      "{lesson_count} {t(lang, \"course.lessons\")}"
                  }
              }
              svg {
                  class: "w-4 h-4 shrink-0 text-slate-400 transition-transform group-data-[state=open]:rotate-180",
                  fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                  path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2",
                      d: "M19 9l-7 7-7-7" }
              }
          }
          CollapsibleContent { class: "text-base text-foreground",
              if !chapter.description.is_empty() {
                  p { class: "px-5 pb-2 text-sm text-slate-500 dark:text-slate-400",
                      "{chapter.description}"
                  }
              }
              ul { class: "border-t border-slate-100 dark:border-slate-800/60",
                  for lesson in chapter.lessons.iter() {
                      LessonRow {
                          course_slug: course_slug.clone(),
                          chapter_slug: chapter.slug.clone(),
                          lesson: lesson.clone(),
                          completed: lesson_completed(&progress, &chapter.slug, &lesson.slug),
                          course_paid,
                      }
                  }
              }
          }
      }
  }
}

#[component]
fn LessonRow(
  course_slug: String,
  chapter_slug: String,
  lesson: LessonSummary,
  completed: bool,
  course_paid: bool,
) -> Element {
  let href = format!("/course/{}/{}/{}", course_slug, chapter_slug, lesson.slug);
  let icon = lesson.kind.icon();
  let kind_label = lesson.kind.as_str();
  // 付费课程：非试看课节加锁标记；试看课节标「试看」。
  let locked = course_paid && !lesson.preview;
  let lang = current_lang();
  rsx! {
      li {
          Link { to: href,
              class: "flex items-center gap-3 px-5 py-3 hover:bg-slate-50 dark:hover:bg-slate-900/60 transition-colors group",
              if completed {
                  span { class: "text-base flex-shrink-0 text-green-500", "✅" }
              } else {
                  span { class: "text-base flex-shrink-0", "{icon}" }
              }
              span { class: "flex-1 text-sm text-slate-700 dark:text-slate-300 group-hover:text-primary",
                  "{lesson.title}"
              }
              if lesson.preview && course_paid {
                  Badge { variant: BadgeVariant::Success, style: BadgeStyle::Soft, size: BadgeSize::Xs, "{t(lang, \"course.preview\")}" }
              }
              if locked {
                  span { class: "text-xs flex-shrink-0 text-slate-400", "🔒" }
              }
              span { class: "text-[10px] uppercase tracking-wider text-slate-400 dark:text-slate-500",
                  "{kind_label}"
              }
              if let Some(ref d) = lesson.duration {
                  span { class: "text-xs text-slate-400 dark:text-slate-500", "{d}" }
              }
          }
      }
  }
}

// ============================================================
// /courses/:slug/:chapter/:lesson  Lesson Page
// 按 LessonKind 自适应布局：Doc / Video / Audio / Code
// ============================================================

/// 课节页：左侧课程大纲 + 正文，两个并列的 SuspenseBoundary（T1，同文档页 S5）：
/// 换节只重取正文，大纲留在原处。课程结构与课节内容都由 use_server_future 服务端预取。
/// 手机上大纲收进抽屉，桌面端随视口宽度自动折叠并支持手动开关（`ReadingLayout`）。
#[component]
pub fn LessonPage(slug: String, chapter: String, lesson: String) -> Element {
  let lang = current_lang();
  let active = format!("/course/{slug}/{chapter}/{lesson}");
  rsx! {
      section { class: "min-h-screen bg-[var(--color-bg)]",
          widgets::ReadingLayout {
              path: active.clone(),
              nav_label: t(lang, "course.outline"),
              custom_nav_trigger: true,
              nav: rsx! {
                  SuspenseBoundary { fallback: |_| VNode::empty(),
                      CourseOutline { slug: slug.clone(), chapter: chapter.clone(), active: active.clone() }
                  }
              },
              SuspenseBoundary {
                  fallback: |_| rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  LessonLoaded {
                      slug: slug.clone(),
                      chapter: chapter.clone(),
                      lesson: lesson.clone(),
                  }
              }
          }
      }
  }
}

/// 课节页左侧大纲：章是分组（值 `chapter:<slug>`）、节是页面（值为站内路径），当前节选中、
/// 所在章展开。进度（✅）是每用户数据，用 use_resource，不进 SSR。
#[component]
fn CourseOutline(slug: String, chapter: String, active: String) -> Element {
  let course_res =
    use_server_future(use_reactive!(|slug| async move { get_course(slug).await.ok().flatten() }))?;
  let progress_res =
    use_resource(use_reactive!(|slug| async move { get_progress(slug).await.unwrap_or_default() }));
  let owned_res =
    use_resource(|| async move { crate::server::list_my_entitlements().await.unwrap_or_default() });
  let mem_res = use_resource(|| async move { crate::server::my_membership().await.ok().flatten() });
  let progress = progress_res.read().clone().unwrap_or_default();

  let Some(Some(course)) = course_res() else {
    return VNode::empty();
  };
  let has_ent = owned_res.read().clone().unwrap_or_default().iter().any(|s| s == &course.slug);
  let is_pro = mem_res.read().clone().flatten().is_some_and(|m| m.active);
  let paid = course.is_paid() && !has_ent && !(course.access_tier == "pro" && is_pro);
  rsx! {
      nav { "aria-label": "{course.title}", class: "min-w-0",
          Link { to: format!("/course/{}", course.slug),
              class: "block px-2 mb-4 text-sm font-semibold leading-snug text-slate-900 dark:text-white hover:text-primary break-words",
              "{course.title}"
          }
          widgets::NavTree {
              label: course.title.clone(),
              active,
              expand: vec![format!("chapter:{chapter}")],
              for ch in course.chapters.iter() {
                  TreeItem {
                      value: format!("chapter:{}", ch.slug),
                      class: "min-w-0 items-start text-xs font-semibold text-slate-500 dark:text-slate-400",
                      group: rsx! {
                          for l in ch.lessons.iter() {
                              TreeItem {
                                  value: format!("/course/{}/{}/{}", course.slug, ch.slug, l.slug),
                                  class: "min-w-0 items-start [[aria-selected=true]>&]:text-primary",
                                  Link { to: format!("/course/{}/{}/{}", course.slug, ch.slug, l.slug),
                                      class: "flex flex-1 min-w-0 items-start gap-2 text-sm py-0.5",
                                      title: "{l.title}",
                                      span { class: "shrink-0 leading-snug",
                                          if lesson_completed(&progress, &ch.slug, &l.slug) { "✅" } else { "{l.kind.icon()}" }
                                      }
                                      span { class: "flex-1 min-w-0 line-clamp-2 leading-snug break-words", "{l.title}" }
                                      if paid && !l.preview {
                                          span { class: "ml-auto shrink-0 text-xs text-slate-400", "🔒" }
                                      }
                                  }
                              }
                          }
                      },
                      span {
                          class: "flex-1 min-w-0 line-clamp-2 leading-snug break-words",
                          title: "{ch.title}",
                          "{ch.title}"
                      }
                  }
              }
          }
      }
  }
}

#[component]
fn LessonLoaded(slug: String, chapter: String, lesson: String) -> Element {
  let lang = current_lang();
  let blog_id = format!("course:{}/{}/{}", slug, chapter, lesson);
  // 课节内容：use_server_future 服务端预取，随（slug, chapter, lesson）变化重取。
  let lesson_res = use_server_future(use_reactive!(|slug, chapter, lesson| async move {
    get_lesson(slug, chapter, lesson).await.ok().flatten()
  }))?;

  match lesson_res() {
    Some(Some(l)) => rsx! {
        // 挂起外层 boundary，不另起一个（PageMeta 自带的 boundary 会让 hydration 编号错位，见 S5）
        widgets::PageMetaTags {
            title: l.title.clone(),
            description: l.doc.as_ref().map(|d| d.description.clone()).unwrap_or_default(),
            path: format!("/course/{slug}/{chapter}/{lesson}"),
        }
        LessonContent {
            lesson: l.clone(),
            blog_id: blog_id.clone(),
            course_slug: slug.clone(),
            chapter_slug: chapter.clone(),
            lesson_slug: lesson.clone(),
        }
        LessonNeighbors { course_slug: slug.clone(), prev: l.prev, next: l.next }
    },
    _ => rsx! {
        div { class: "mb-6 flex flex-wrap items-center gap-3",
            widgets::ReadingNavToggle { label: t(lang, "course.outline") }
            Link { to: format!("/course/{slug}"),
                class: "inline-flex items-center gap-1 text-sm text-primary hover:underline",
                "← {t(lang, \"course.back_outline\")}"
            }
        }
        widgets::NotFound { message: t(lang, "course.lesson_not_found") }
    },
  }
}

/// 正文下方的上一节 / 下一节（T1）。
#[component]
fn LessonNeighbors(
  course_slug: String,
  prev: Option<LessonLink>,
  next: Option<LessonLink>,
) -> Element {
  if prev.is_none() && next.is_none() {
    return VNode::empty();
  }
  let lang = current_lang();
  rsx! {
      nav { class: "mt-12 pt-6 border-t border-slate-200 dark:border-slate-800 grid grid-cols-1 sm:grid-cols-2 gap-4",
          if let Some(link) = prev {
              Link {
                  to: format!("/course/{course_slug}/{}", link.path),
                  rel: "prev",
                  class: "block rounded-lg border border-slate-200 dark:border-slate-800 p-4 hover:border-primary transition-colors",
                  span { class: "block text-xs text-slate-500 dark:text-slate-400", "← {t(lang, \"course.prev\")}" }
                  span { class: "block mt-1 font-medium text-slate-900 dark:text-white", "{link.title}" }
              }
          }
          if let Some(link) = next {
              Link {
                  to: format!("/course/{course_slug}/{}", link.path),
                  rel: "next",
                  class: "block rounded-lg border border-slate-200 dark:border-slate-800 p-4 hover:border-primary transition-colors text-right sm:col-start-2",
                  span { class: "block text-xs text-slate-500 dark:text-slate-400", "{t(lang, \"course.next\")} →" }
                  span { class: "block mt-1 font-medium text-slate-900 dark:text-white", "{link.title}" }
              }
          }
      }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompanionTab {
  Code,
  Toc,
}

/// Lesson 主体：
/// - 顶部收敛统一操作栏（大纲开关、返回、内联标注开关、配套源码显隐切换）；
/// - 含 `code/` 课节启用宽屏双栏工作台（正文与右侧源码面板顶边齐平，右栏顶部分段切换「配套源码 / 本页目录」）；
/// - 纯图文课节与 `/docs` 保持一致的居中阅读列 + 右侧纤细目录。
#[component]
fn LessonContent(
  lesson: Lesson,
  blog_id: String,
  course_slug: String,
  chapter_slug: String,
  lesson_slug: String,
) -> Element {
  let lang = current_lang();
  let has_side_code = !lesson.code.is_empty() && lesson.kind != LessonKind::Code;
  let has_downloads = !lesson.downloads.is_empty();
  let toc = lesson.doc.as_ref().map(|d| widgets::heading_outline(&d.markdown)).unwrap_or_default();
  let has_toc = toc.len() >= widgets::toc::MIN_ENTRIES;
  let resource_path = format!("{}/{}/{}", course_slug, chapter_slug, lesson_slug);

  let mut code_open = use_signal(|| true);
  let mut right_tab = use_signal(|| CompanionTab::Code);

  // 换节时恢复默认激活「配套源码」页签并开启宽屏代码栏。
  {
    let rp = resource_path.clone();
    use_effect(use_reactive!(|rp| {
      let _ = rp;
      right_tab.set(CompanionTab::Code);
      code_open.set(true);
    }));
  }

  let show_side_code = has_side_code && !lesson.locked && code_open();

  // 同步宽屏状态给外层 ReadingLayout（驱动 1536px vs 1024px 侧栏自动折叠断点）。
  {
    let workspace = widgets::use_reading_workspace();
    use_effect(use_reactive!(|show_side_code| {
      if let Some(mut ctrl) = workspace {
        ctrl.set_wide_mode(show_side_code);
      }
    }));
  }

  // 统一顶部操作栏
  let top_bar = rsx! {
      div { class: "mb-6 flex flex-wrap items-center justify-between gap-3 border-b border-slate-200/80 dark:border-slate-800/80 pb-3",
          div { class: "flex flex-wrap items-center gap-3 min-w-0",
              widgets::ReadingNavToggle { label: t(lang, "course.outline") }
              Link { to: format!("/course/{course_slug}"),
                  class: "inline-flex items-center gap-1 text-sm text-primary hover:underline",
                  "← {t(lang, \"course.back_outline\")}"
              }
          }
          if !lesson.locked {
              div { class: "flex flex-wrap items-center gap-2",
                  AnnotationLayer {
                      resource_kind: "course".to_string(),
                      resource_path: resource_path.clone(),
                      inline: true,
                  }
                  if has_side_code {
                      button {
                          r#type: "button",
                          class: if code_open() {
                              "inline-flex items-center gap-1.5 h-8 rounded-lg border border-primary/40 bg-primary/10 px-2.5 text-xs font-semibold text-primary hover:bg-primary/15 transition-colors cursor-pointer"
                          } else {
                              "inline-flex items-center gap-1.5 h-8 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 px-2.5 text-xs font-medium text-slate-700 dark:text-slate-200 hover:border-primary/60 hover:text-primary transition-colors cursor-pointer"
                          },
                          "aria-pressed": code_open().to_string(),
                          onclick: move |_| {
                              let next = !code_open();
                              code_open.set(next);
                              if next {
                                  right_tab.set(CompanionTab::Code);
                              }
                          },
                          svg {
                              class: "w-3.5 h-3.5 shrink-0",
                              fill: "none",
                              stroke: "currentColor",
                              view_box: "0 0 24 24",
                              "aria-hidden": "true",
                              path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M16 18l6-6-6-6M8 6l-6 6 6 6" }
                          }
                          if code_open() {
                              "{t(lang, \"course.code_hide\")} ({lesson.code.len()})"
                          } else {
                              "{t(lang, \"course.code_show\")} ({lesson.code.len()})"
                          }
                      }
                  }
              }
          }
      }
  };

  // M4c：锁定课节只渲染头部 + 回跳轮询 + Paywall，不渲染正文/资源/标注。
  if lesson.locked {
    let lesson_return_path = format!("/course/{course_slug}/{chapter_slug}/{lesson_slug}");
    return rsx! {
        div { "data-reading-wide": "false",
            {top_bar}
            div { class: "max-w-3xl mx-auto",
                CheckoutReturnEntry {}
                div { class: "flex items-center gap-2 mb-3 text-xs font-semibold text-slate-500 dark:text-slate-400",
                    span { "aria-hidden": "true", class: "text-base", "🔒" }
                    span {
                        if lesson.access_tier == "pro" {
                            "{t(lang, \"pay.paywall.pro_title\")}"
                        } else {
                            "{t(lang, \"pay.paywall.title\")}"
                        }
                    }
                }
                h1 { class: "text-2xl sm:text-3xl font-extrabold tracking-tight text-slate-900 dark:text-white leading-tight mb-6",
                    "{lesson.title}"
                }
                LessonPaywall {
                    course_slug: course_slug.clone(),
                    access_tier: lesson.access_tier.clone(),
                    pricing: lesson.pricing.clone(),
                    return_path: Some(lesson_return_path),
                }
            }
        }
    };
  }

  let show_media_meta = lesson.kind != LessonKind::Doc
    || lesson.audio.as_ref().and_then(|a| a.duration.as_ref()).is_some();

  let lesson_header = rsx! {
      if show_media_meta {
          div { class: "flex flex-wrap items-center gap-2 mb-3 text-xs font-medium text-slate-500 dark:text-slate-400",
              if lesson.kind != LessonKind::Doc {
                  span { class: "inline-flex items-center gap-1 rounded-full bg-slate-100 dark:bg-slate-800 px-2.5 py-0.5 text-slate-700 dark:text-slate-200",
                      span { "{lesson.kind.icon()}" }
                      span { class: "uppercase tracking-wider text-[11px]", "{lesson.kind.as_str()}" }
                  }
              }
              if let Some(audio) = lesson.audio.as_ref() {
                  if let Some(d) = audio.duration.as_ref() {
                      span { "🎧 {d}" }
                  }
              }
          }
      }
      h1 { class: "text-2xl sm:text-3xl font-extrabold tracking-tight text-slate-900 dark:text-white leading-tight mb-6",
          "{lesson.title}"
      }
      if show_side_code {
          div { class: "lg:hidden mb-6",
              a {
                  href: "#lesson-code",
                  class: "inline-flex items-center gap-2 rounded-xl border border-primary/30 bg-primary/8 px-3.5 py-2 text-xs font-semibold text-primary hover:bg-primary/15 transition-colors",
                  span { "💻" }
                  span { "{t(lang, \"course.code_jump\")} ({lesson.code.len()})" }
                  span { "↓" }
              }
          }
      }
  };

  if show_side_code {
    let active_tab = if has_toc { right_tab() } else { CompanionTab::Code };
    return rsx! {
        div { "data-reading-wide": "true",
            {top_bar}
            div { class: "grid grid-cols-1 lg:grid-cols-[minmax(0,1fr)_minmax(24rem,44%)] xl:grid-cols-[minmax(0,1fr)_minmax(28rem,46%)] gap-8 items-start",
                article { class: "min-w-0",
                    {lesson_header}
                    {render_main_area(&lesson, &blog_id)}
                    CompleteLessonButton {
                        course_slug: course_slug.clone(),
                        chapter_slug: chapter_slug.clone(),
                        lesson_slug: lesson_slug.clone(),
                    }
                }
                aside {
                    id: "lesson-code",
                    class: "min-w-0 space-y-4 lg:sticky lg:top-16 lg:max-h-[calc(100vh-5rem)] lg:flex lg:flex-col scroll-mt-20",
                    if has_toc {
                        div {
                            class: "inline-flex w-full rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-100/90 dark:bg-slate-900/90 p-1 gap-1 shrink-0",
                            role: "tablist",
                            "aria-label": "{t(lang, \"course.code_tab\")}",
                            button {
                                r#type: "button",
                                role: "tab",
                                "aria-selected": (active_tab == CompanionTab::Code).to_string(),
                                class: if active_tab == CompanionTab::Code {
                                    "flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg bg-white dark:bg-slate-800 px-3 py-1.5 text-xs font-semibold text-slate-900 dark:text-white shadow-xs transition-colors cursor-pointer"
                                } else {
                                    "flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white transition-colors cursor-pointer"
                                },
                                onclick: move |_| right_tab.set(CompanionTab::Code),
                                span { "{t(lang, \"course.code_tab\")}" }
                                span { class: "rounded-full bg-primary/15 px-1.5 py-0.2 text-[10px] font-mono text-primary",
                                    "{lesson.code.len()}"
                                }
                            }
                            button {
                                r#type: "button",
                                role: "tab",
                                "aria-selected": (active_tab == CompanionTab::Toc).to_string(),
                                class: if active_tab == CompanionTab::Toc {
                                    "flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg bg-white dark:bg-slate-800 px-3 py-1.5 text-xs font-semibold text-slate-900 dark:text-white shadow-xs transition-colors cursor-pointer"
                                } else {
                                    "flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white transition-colors cursor-pointer"
                                },
                                onclick: move |_| right_tab.set(CompanionTab::Toc),
                                "{t(lang, \"toc.title\")}"
                            }
                        }
                    }
                    if active_tab == CompanionTab::Code {
                        CodeTabs { files: lesson.code.clone(), companion: true }
                    } else {
                        div { class: "rounded-2xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900/60 p-4 overflow-y-auto max-h-[calc(100vh-9.5rem)]",
                            widgets::OnThisPage { entries: toc, title: t(lang, "toc.title") }
                        }
                    }
                    if has_downloads {
                        DownloadList { items: lesson.downloads.clone() }
                    }
                }
            }
        }
    };
  }

  // 纯图文课节 / 用户已收起源码栏 / Code 专项课节：与 `/docs` 统一居中阅读列 + 纤细右栏
  rsx! {
      div { "data-reading-wide": "false",
          {top_bar}
          div { class: "flex justify-center gap-10",
              article { class: "min-w-0 flex-1 max-w-3xl",
                  {lesson_header}
                  {render_main_area(&lesson, &blog_id)}
                  CompleteLessonButton {
                      course_slug: course_slug.clone(),
                      chapter_slug: chapter_slug.clone(),
                      lesson_slug: lesson_slug.clone(),
                  }
              }
              if has_toc || has_downloads {
                  aside { class: "hidden xl:block w-56 shrink-0",
                      div { class: "sticky top-20 max-h-[calc(100vh-6rem)] overflow-y-auto space-y-6",
                          if has_toc {
                              widgets::OnThisPage { entries: toc, title: t(lang, "toc.title") }
                          }
                          if has_downloads {
                              DownloadList { items: lesson.downloads.clone() }
                          }
                      }
                  }
              }
          }
      }
  }
}

/// 付费墙：锁定课节的占位卡片 + 购买/Pro 会员入口（M5d + M6b）。
#[component]
fn LessonPaywall(
  course_slug: String,
  access_tier: String,
  pricing: Pricing,
  #[props(default)] return_path: Option<String>,
) -> Element {
  let lang = current_lang();
  let price = pricing.list_price(use_region());
  let is_pro_course = access_tier == "pro";
  let has_membership_plans =
    !app_core::settings::SiteConfig::active().membership.valid_plans().is_empty();
  rsx! {
      div { class: card_class("rounded-2xl p-10 text-center max-w-xl mx-auto"),
          div { "aria-hidden": "true", class: "w-14 h-14 mx-auto rounded-full bg-primary/10 flex items-center justify-center text-3xl mb-5",
              "🔒"
          }
          h2 { class: "text-xl font-bold text-slate-900 dark:text-white",
              if is_pro_course {
                  "{t(lang, \"pay.paywall.pro_title\")}"
              } else {
                  "{t(lang, \"pay.paywall.title\")}"
              }
          }
          p { class: "mt-3 text-slate-600 dark:text-slate-400 leading-relaxed",
              if is_pro_course {
                  "{t(lang, \"pay.paywall.pro_body\")}"
              } else {
                  "{t(lang, \"pay.paywall.body\")}"
              }
          }
          if is_pro_course {
              div { class: "mt-6 flex flex-wrap items-center justify-center gap-3",
                  if has_membership_plans {
                      Link {
                          to: "/pricing",
                          class: button_class(ButtonVariant::Primary, ButtonSize::Md, UiDensity::Comfortable, "px-6 font-semibold"),
                          "{t(lang, \"pay.membership.unlock_pro_cta\")}"
                      }
                  }
                  if price.amount > 0 {
                      PurchaseEntry { course_slug, pricing, return_path }
                  }
              }
              p { class: "mt-4 text-sm text-slate-400", "{t(lang, \"pay.paywall.pro_hint\")}" }
          } else {
              if price.amount > 0 {
                  div { class: "mt-5 text-3xl font-extrabold text-primary", "{price.label()}" }
              }
              div { class: "mt-6",
                  PurchaseEntry { course_slug, pricing, return_path }
              }
              p { class: "mt-4 text-sm text-slate-400",
                  "{t(lang, \"pay.paywall.hint\")}"
              }
          }
      }
  }
}

/// 支付回跳确认横幅包装（`payments` 关闭时为空）。
#[component]
fn CheckoutReturnEntry() -> Element {
  #[cfg(feature = "payments")]
  {
    rsx! { crate::pay_ui::CheckoutReturnBanner {} }
  }
  #[cfg(not(feature = "payments"))]
  {
    VNode::empty()
  }
}

/// 购买入口（PM4 feature 门控）：`payments` 开启时渲染在线购买按钮；
/// 关闭时退化为「联系管理员开通」提示（权益仍可由 /admin/entitlements
/// 手动授予，Paywall 鉴权不变）。
#[component]
fn PurchaseEntry(
  course_slug: String,
  pricing: Pricing,
  #[props(default)] return_path: Option<String>,
) -> Element {
  #[cfg(feature = "payments")]
  {
    rsx! {
        crate::pay_ui::PurchaseButton { course_slug, pricing, return_path }
    }
  }
  #[cfg(not(feature = "payments"))]
  {
    let _ = (course_slug, pricing, return_path);
    let lang = current_lang();
    rsx! {
        span { class: "inline-flex items-center rounded-md bg-slate-100 dark:bg-slate-800 px-4 py-2.5 text-sm font-medium text-slate-500 dark:text-slate-400",
            "{t(lang, \"pay.offline\")}"
        }
    }
  }
}

// ============================================================
// Complete-lesson button (PR-C)
// ============================================================

#[component]
fn CompleteLessonButton(course_slug: String, chapter_slug: String, lesson_slug: String) -> Element {
  let mut completed = use_signal(|| false);
  let mut pending = use_signal(|| false);
  let cs = course_slug.clone();
  let lp = format!("{}/{}", chapter_slug, lesson_slug);

  // 取当前 lesson 的完成状态；换节时组件不重建（SPA 导航），所以随课节重取并先清掉旧状态。
  {
    let cs2 = cs.clone();
    let lp2 = lp.clone();
    use_effect(use_reactive!(|cs2, lp2| {
      completed.set(false);
      spawn(async move {
        let list = get_progress(cs2).await.unwrap_or_default();
        if list.iter().any(|p| p.completed && p.lesson_path == lp2) {
          completed.set(true);
        }
      });
    }));
  }

  rsx! {
      div { class: "mt-12 pt-8 border-t border-slate-200 dark:border-slate-800 flex items-center gap-4",
          Button {
              variant: if completed() { ButtonVariant::Secondary } else { ButtonVariant::Primary },
              loading: pending(),
              class: if completed() { "px-5 cursor-default bg-success/15 text-success hover:bg-success/15" } else { "px-5" },
              onclick: move |_| {
                  if completed() || pending() { return; }
                  let cs = cs.clone();
                  let lp = lp.clone();
                  pending.set(true);
                  spawn(async move {
                      let res = mark_lesson_complete(cs, lp, true).await;
                      pending.set(false);
                      if res.is_ok() {
                          completed.set(true);
                      }
                  });
              },
              if completed() {
                  "✅ 已完成本节"
              } else {
                  "标记完成本节"
              }
          }
          span { class: "text-xs text-slate-400 dark:text-slate-500",
              "需登录才能记录进度"
          }
      }
  }
}

// ============================================================
// Annotation layer (PR-D)
// 导出供其它资源页（doc / blog）复用
// ============================================================

#[component]
pub fn AnnotationLayer(
  resource_kind: String,
  resource_path: String,
  #[props(default = false)] inline: bool,
) -> Element {
  let cfg_res = use_resource(|| async move { get_annotations_config().await.unwrap_or_default() });
  let cfg = cfg_res.read().as_ref().cloned().unwrap_or(AnnotationsConfig {
    course: false,
    doc: false,
    blog: false,
  });
  let enabled = match resource_kind.as_str() {
    "course" => cfg.course,
    "doc" => cfg.doc,
    "blog" => cfg.blog,
    _ => false,
  };
  if !enabled {
    return rsx! { div { class: "hidden" } };
  }

  // 加载现有标注并交给 JS 渲染
  // 随资源路径重取：SPA 换页时组件不重建。
  let kind_for_eff = resource_kind.clone();
  let path_for_eff = resource_path.clone();
  use_effect(use_reactive!(|kind_for_eff, path_for_eff| {
    spawn(async move {
      let list =
        list_annotations(kind_for_eff.clone(), path_for_eff.clone()).await.unwrap_or_default();
      inject_annotations(&kind_for_eff, &path_for_eff, &list);
    });
  }));

  rsx! { AnnotationToggle { inline } }
}

/// 标注显隐按钮：切换 `body.no-anno` 类以隐藏/显示标注样式（仅视图层，数据不动）。
/// 课节页使用 `inline: true` 融入顶部操作栏；文档与博客页沿用浮动图标按钮。
/// 状态本地管理，选择记在 `localStorage['rie-anno-visible']`。
#[component]
fn AnnotationToggle(#[props(default = false)] inline: bool) -> Element {
  let lang = current_lang();
  // 初始从 localStorage 同步一下状态，后续完全本地主导
  let mut visible = use_signal(|| true);
  use_effect(move || {
    let v = widgets::browser::storage_get("rie-anno-visible").as_deref() != Some("0");
    widgets::browser::set_class(false, "no-anno", !v);
    visible.set(v);
  });

  let label = if visible() { t(lang, "course.anno_hide") } else { t(lang, "course.anno_show") };
  let icon_tone = if visible() { "text-foreground" } else { "text-muted-foreground" };
  let on_toggle = move |_| {
    let next = !visible();
    visible.set(next);
    // 防御性：同时走 CSS 类（未来新创建的 span）+ 逐个 inline style。
    // 原因：!important 的 CSS 规则在某些热重载 / 幂等拦截场景下可能
    // 未被重新注入的样式表覆盖，直接写 inline style 最保险。
    widgets::browser::storage_set("rie-anno-visible", if next { "1" } else { "0" });
    widgets::browser::set_class(false, "no-anno", !next);
    widgets::browser::set_inline_styles(
      "span.rie-anno",
      &[("background", "transparent"), ("text-decoration", "none"), ("outline", "none")],
      !next,
    );
  };

  if inline {
    return rsx! {
        button {
            r#type: "button",
            class: if visible() {
                "inline-flex items-center gap-1.5 h-8 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 px-2.5 text-xs font-medium text-slate-700 dark:text-slate-200 hover:border-primary/60 hover:text-primary transition-colors cursor-pointer"
            } else {
                "inline-flex items-center gap-1.5 h-8 rounded-lg border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/50 px-2.5 text-xs font-medium text-slate-400 dark:text-slate-500 hover:text-slate-700 dark:hover:text-slate-200 transition-colors cursor-pointer"
            },
            title: "{label}",
            "aria-label": "{label}",
            "aria-pressed": visible().to_string(),
            onclick: on_toggle,
            svg {
                class: "w-3.5 h-3.5 shrink-0",
                view_box: "0 0 24 24",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2",
                stroke_linecap: "round",
                stroke_linejoin: "round",
                "aria-hidden": "true",
                path { d: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" }
                circle { cx: "12", cy: "12", r: "3" }
                if !visible() {
                    path { d: "M3 3l18 18" }
                }
            }
            span { class: "max-sm:hidden", "{t(lang, \"course.anno_label\")}" }
        }
    };
  }

  rsx! {
      Button {
          r#type: "button",
          variant: ButtonVariant::Outline,
          size: ButtonSize::Icon,
          class: "fixed top-20 right-6 z-[9999] rounded-full shadow-lg {icon_tone}",
          title: "{label}",
          "aria-label": "{label}",
          onclick: on_toggle,
          // 单一 SVG 眼睛图标，隐藏状态多一道斜线
          svg {
              width: "20",
              height: "20",
              view_box: "0 0 24 24",
              fill: "none",
              stroke: "currentColor",
              stroke_width: "2",
              stroke_linecap: "round",
              stroke_linejoin: "round",
              path { d: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z" }
              circle { cx: "12", cy: "12", r: "3" }
              if !visible() {
                  path { d: "M3 3l18 18" }
              }
          }
      }
  }
}

/// 把标注数据交给 `assets/js/annotations.js` 来在 DOM 上包裹 span
fn inject_annotations(kind: &str, path: &str, list: &[Annotation]) {
  let payload = serde_json::json!({
      "kind": kind,
      "path": path,
      "items": list,
  });
  let data = serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string());
  // annotations.js 未加载时先挂到全局，它加载后自取
  if !widgets::browser::call_global("RIE_ANNO", "apply", Some(&data)) {
    widgets::browser::set_global_json("__rieAnnoPending", &data);
  }
}

/// 主区布局分派（按 kind）
fn render_main_area(lesson: &Lesson, blog_id: &str) -> Element {
  match lesson.kind {
    LessonKind::Doc => render_doc_main(lesson, blog_id),
    LessonKind::Video => render_video_main(lesson, blog_id),
    LessonKind::Audio => render_audio_main(lesson, blog_id),
    LessonKind::Code => render_code_main(lesson, blog_id),
  }
}

/// Doc Lesson：顶部紧凑音频条 + 可折叠视频块 + Markdown 正文
fn render_doc_main(lesson: &Lesson, blog_id: &str) -> Element {
  let markdown = lesson.doc.as_ref().map(|d| d.markdown.clone()).unwrap_or_default();
  rsx! {
      if let Some(audio) = lesson.audio.as_ref() {
          CompactAudioBar { audio: audio.clone() }
      }
      if let Some(video) = lesson.video.as_ref() {
          CollapsibleVideo { video: video.clone() }
      }
      div { class: "text-slate-700 dark:text-slate-200",
          Markdown { content: markdown, blog_id: blog_id.to_string() }
      }
  }
}

/// Video Lesson：顶部 16:9 视频 + 下方如有 index.md 则作为笔记/字幕
fn render_video_main(lesson: &Lesson, blog_id: &str) -> Element {
  rsx! {
      if let Some(video) = lesson.video.as_ref() {
          VideoPlayer { video: video.clone() }
      }
      if let Some(audio) = lesson.audio.as_ref() {
          div { class: "mt-4",
              CompactAudioBar { audio: audio.clone() }
          }
      }
      if let Some(doc) = lesson.doc.as_ref() {
          div { class: "mt-8 text-slate-700 dark:text-slate-200",
              Markdown { content: doc.markdown.clone(), blog_id: blog_id.to_string() }
          }
      }
  }
}

/// Audio Lesson：顶部音频卡片 + 下方 index.md 转写/笔记
fn render_audio_main(lesson: &Lesson, blog_id: &str) -> Element {
  rsx! {
      if let Some(audio) = lesson.audio.as_ref() {
          AudioCard { audio: audio.clone(), title: lesson.title.clone() }
      }
      if let Some(doc) = lesson.doc.as_ref() {
          div { class: "mt-8 text-slate-700 dark:text-slate-200",
              Markdown { content: doc.markdown.clone(), blog_id: blog_id.to_string() }
          }
      }
  }
}

/// Code Lesson：主区即代码 Tab（右侧栏不再重复） + 下方 index.md 题解
fn render_code_main(lesson: &Lesson, blog_id: &str) -> Element {
  rsx! {
      if !lesson.code.is_empty() {
          CodeTabs { files: lesson.code.clone(), large: true }
      } else {
          div { class: "text-sm text-slate-500", "本课节暂无代码文件。" }
      }
      if let Some(doc) = lesson.doc.as_ref() {
          div { class: "mt-8 text-slate-700 dark:text-slate-200",
              Markdown { content: doc.markdown.clone(), blog_id: blog_id.to_string() }
          }
      }
  }
}

// ============================================================
// Reusable presentational pieces
// ============================================================

/// 紧凑音频条（Doc Lesson 顶部 / Video Lesson 辅助位）
#[component]
fn CompactAudioBar(audio: MediaRef) -> Element {
  rsx! {
      div { class: "sticky top-14 z-10 my-4 px-4 py-3 rounded-xl border border-slate-200 dark:border-slate-800 bg-white/80 dark:bg-slate-900/80 backdrop-blur flex items-center gap-3 shadow-sm",
          span { class: "text-base", "🎧" }
          audio { class: "flex-1 h-8", controls: true, src: "{audio.url}" }
          if let Some(d) = audio.duration.as_ref() {
              span { class: "text-xs text-slate-400", "{d}" }
          }
      }
  }
}

/// 可折叠视频块（Doc Lesson 辅助位）
#[component]
fn CollapsibleVideo(video: MediaRef) -> Element {
  let poster = video.poster.clone().unwrap_or_default();
  let url = video.url.clone();
  rsx! {
      Collapsible {
          default_open: true,
          class: "gap-0 my-6 rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-900 overflow-hidden",
          CollapsibleTrigger {
              class: "group w-full rounded-none px-4 py-2.5 text-left hover:bg-slate-50 hover:text-foreground dark:hover:bg-slate-900/60",
              span { class: "text-sm font-medium text-slate-700 dark:text-slate-200 flex items-center gap-2",
                  "🎬 课节视频"
                  if let Some(d) = video.duration.as_ref() {
                      span { class: "text-xs text-slate-400 font-normal", "{d}" }
                  }
              }
              svg {
                  class: "w-4 h-4 shrink-0 text-slate-400 transition-transform group-data-[state=open]:rotate-180",
                  fill: "none", stroke: "currentColor", view_box: "0 0 24 24",
                  path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M19 9l-7 7-7-7" }
              }
          }
          CollapsibleContent { class: "aspect-video w-full bg-black",
              video {
                  class: "w-full h-full",
                  controls: true,
                  src: "{url}",
                  poster: if !poster.is_empty() { "{poster}" },
              }
          }
      }
  }
}

/// 主视频播放器（Video Lesson）
#[component]
fn VideoPlayer(video: MediaRef) -> Element {
  let poster = video.poster.clone().unwrap_or_default();
  let url = video.url.clone();
  rsx! {
      div { class: "aspect-video w-full rounded-2xl overflow-hidden bg-black shadow-xl",
          video {
              class: "w-full h-full",
              controls: true,
              src: "{url}",
              poster: if !poster.is_empty() { "{poster}" },
          }
      }
  }
}

/// 主音频卡片（Audio Lesson）
#[component]
fn AudioCard(audio: MediaRef, title: String) -> Element {
  rsx! {
      div { class: "relative overflow-hidden rounded-2xl bg-slate-900 shadow-xl border border-slate-200 dark:border-slate-800",
          div { class: "p-8 md:p-10 flex flex-col items-center text-center",
              div { class: "w-24 h-24 rounded-full bg-primary/20 flex items-center justify-center mb-6",
                  span { class: "text-5xl", "🎧" }
              }
              h3 { class: "text-2xl font-bold text-white mb-2", "{title}" }
              if let Some(d) = audio.duration.as_ref() {
                  div { class: "text-sm text-slate-400 mb-6", "时长 {d}" }
              }
              audio {
                  class: "w-full max-w-2xl focus:outline-none",
                  controls: true,
                  src: "{audio.url}",
              }
          }
      }
  }
}

// ============================================================
// Code Tabs (unified dark IDE workbench + fullscreen dialog)
// ============================================================

fn code_file_dot_class(lang: &str) -> &'static str {
  match lang.to_ascii_lowercase().as_str() {
    "rust" | "rs" => "bg-orange-400",
    "toml" => "bg-amber-400",
    "python" | "py" => "bg-sky-400",
    "json" => "bg-emerald-400",
    "bash" | "sh" | "shell" | "zsh" => "bg-violet-400",
    "yaml" | "yml" => "bg-rose-400",
    "typescript" | "ts" | "javascript" | "js" => "bg-yellow-300",
    "sql" => "bg-cyan-400",
    _ => "bg-slate-400",
  }
}

fn code_line_count(content: &str) -> usize {
  if content.is_empty() {
    0
  } else {
    content.lines().count()
  }
}

#[component]
fn CodeTabs(
  files: Vec<CodeFile>,
  #[props(default = false)] large: bool,
  #[props(default = false)] companion: bool,
) -> Element {
  let lang = current_lang();
  let mut active = use_signal(|| 0usize);
  let mut fullscreen = use_signal(|| false);
  let active_idx = active().min(files.len().saturating_sub(1));
  let active_file = files.get(active_idx).cloned();

  // 页签切换、课程 SPA 导航或打开全屏弹窗后触发 PrismJS 语法着色。
  let active_key = active_file.as_ref().map(|f| f.raw_url.clone()).unwrap_or_default();
  use_effect(move || {
    let _ = (active(), fullscreen(), active_key.clone());
    widgets::browser::call_global("Prism", "highlightAll", None);
  });

  rsx! {
      CodeWorkbenchFrame {
          files: files.clone(),
          active_idx,
          on_select: move |idx| active.set(idx),
          on_fullscreen: Some(EventHandler::new(move |_| fullscreen.set(true))),
          large,
          companion,
          in_modal: false,
      }
      Dialog { open: fullscreen(), on_open_change: move |v| fullscreen.set(v),
          DialogOverlay { class: "z-[70] bg-black/70 backdrop-blur-xs" }
          DialogContent {
              class: "z-[70] w-[94vw] max-w-6xl p-0 gap-0 rounded-2xl border border-slate-800 bg-[#141618] text-slate-100 overflow-hidden shadow-2xl",
              style: "color-scheme: dark;",
              div { class: "flex items-center justify-between px-4 py-3 border-b border-slate-800 bg-[#111315]",
                  DialogTitle { class: "text-sm font-semibold text-slate-100 flex items-center gap-2",
                      span { "💻" }
                      span { "{t(lang, \"course.code_tab\")}" }
                      if let Some(ref f) = active_file {
                          span { class: "text-xs font-mono font-normal text-slate-400", "· {f.name}" }
                      }
                  }
                  DialogClose { class: "static text-lg leading-none text-slate-400 hover:text-white px-2 py-1 rounded-md hover:bg-slate-800",
                      span { "aria-hidden": "true", "×" }
                      span { class: "sr-only", "{t(lang, \"pay.close\")}" }
                  }
              }
              if fullscreen() {
                  CodeWorkbenchFrame {
                      files: files.clone(),
                      active_idx,
                      on_select: move |idx| active.set(idx),
                      on_fullscreen: None,
                      large: true,
                      companion: false,
                      in_modal: true,
                  }
              }
          }
      }
  }
}

#[component]
fn CodeWorkbenchFrame(
  files: Vec<CodeFile>,
  active_idx: usize,
  on_select: EventHandler<usize>,
  on_fullscreen: Option<EventHandler<()>>,
  large: bool,
  companion: bool,
  in_modal: bool,
) -> Element {
  let lang = current_lang();
  let active_file = files.get(active_idx).cloned();
  let frame_class = if in_modal {
    "flex flex-col bg-[#1d1f21] text-slate-200 overflow-hidden"
  } else if large {
    "flex flex-col rounded-2xl border border-slate-800/90 bg-[#1d1f21] text-slate-200 shadow-lg overflow-hidden"
  } else {
    "flex flex-col rounded-2xl border border-slate-800/90 bg-[#1d1f21] text-slate-200 shadow-md overflow-hidden min-h-0"
  };

  rsx! {
      div { class: "{frame_class}", style: "color-scheme: dark;",
          // 顶部深色文件页签栏 + 5 个以上文件时提供右侧快速下拉切换
          div { class: "flex items-center gap-1 border-b border-slate-800/90 bg-[#141618] px-2",
              div {
                  class: "flex-1 min-w-0 flex items-center gap-0.5 overflow-x-auto",
                  role: "tablist",
                  "aria-label": "{t(lang, \"course.code_tab\")}",
                  for (i, f) in files.iter().enumerate() {
                      {
                          let selected = i == active_idx;
                          let dot = code_file_dot_class(&f.lang);
                          let tab_cls = if selected {
                              "inline-flex items-center gap-1.5 shrink-0 whitespace-nowrap border-b-2 border-primary bg-[#1d1f21] px-3 py-2 text-xs font-mono font-medium text-white transition-colors cursor-pointer"
                          } else {
                              "inline-flex items-center gap-1.5 shrink-0 whitespace-nowrap border-b-2 border-transparent px-3 py-2 text-xs font-mono text-slate-400 hover:text-slate-200 hover:bg-white/5 transition-colors cursor-pointer"
                          };
                          rsx! {
                              button {
                                  key: "{i}-{f.name}",
                                  r#type: "button",
                                  role: "tab",
                                  "aria-selected": selected.to_string(),
                                  class: "{tab_cls}",
                                  onclick: move |_| on_select.call(i),
                                  span { class: "w-1.5 h-1.5 rounded-full shrink-0 {dot}", "aria-hidden": "true" }
                                  span { "{f.name}" }
                              }
                          }
                      }
                  }
              }
              if files.len() >= 5 {
                  select {
                      class: "shrink-0 my-1 rounded-md border border-slate-700 bg-[#1d1f21] px-2 py-1 text-[11px] font-mono text-slate-200 focus:outline-none focus:ring-1 focus:ring-primary cursor-pointer",
                      "aria-label": "{t(lang, \"course.code_select_file\")}",
                      value: "{active_idx}",
                      onchange: move |evt| {
                          if let Ok(idx) = evt.value().parse::<usize>() {
                              on_select.call(idx);
                          }
                      },
                      for (i, f) in files.iter().enumerate() {
                          option { key: "opt-{i}", value: "{i}", "{f.name}" }
                      }
                  }
              }
          }
          if let Some(file) = active_file {
              // 按索引 + raw_url 重挂：Prism 已将 <code> 替换为高亮 span，跨节同名文件（如 Cargo.toml）也必须重建节点。
              CodePanel {
                  key: "{active_idx}-{file.raw_url}",
                  file,
                  large,
                  companion,
                  in_modal,
                  on_fullscreen,
              }
          }
      }
  }
}

#[component]
fn CodePanel(
  file: CodeFile,
  large: bool,
  companion: bool,
  in_modal: bool,
  on_fullscreen: Option<EventHandler<()>>,
) -> Element {
  let lang = current_lang();
  let CodeFile { name, lang: code_lang, content, raw_url } = file;
  let line_count = code_line_count(&content);
  let lang_badge =
    if code_lang.is_empty() { "TEXT".to_string() } else { code_lang.to_ascii_uppercase() };
  let max_h_class = if in_modal {
    "h-[74vh]"
  } else if companion {
    "max-h-[calc(100vh-14.5rem)] min-h-[16rem]"
  } else if large {
    "max-h-[70vh]"
  } else {
    "max-h-[60vh]"
  };
  let copy_payload = content.clone();
  let mut copied = use_signal(|| false);

  rsx! {
      div { class: "flex flex-col min-h-0",
          // 统一深色次级操作栏：语言 / 行数 / 复制反馈 / 下载 / 全屏
          div { class: "flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-[11px] text-slate-400 bg-[#191b1e] border-b border-slate-800/80",
              div { class: "flex items-center gap-2 font-mono",
                  span { class: "rounded bg-slate-800 px-1.5 py-0.5 text-[10px] font-semibold text-slate-300",
                      "{lang_badge}"
                  }
                  span { "{line_count} {t(lang, \"course.code_lines\")}" }
              }
              div { class: "flex items-center gap-1",
                  button {
                      r#type: "button",
                      class: if copied() {
                          "px-2 py-0.5 rounded text-emerald-400 bg-emerald-500/10 font-medium transition-colors cursor-pointer"
                      } else {
                          "px-2 py-0.5 rounded text-slate-300 hover:bg-slate-800 hover:text-white transition-colors cursor-pointer"
                      },
                      onclick: move |_| {
                          let text = copy_payload.clone();
                          spawn(async move {
                              if widgets::browser::copy_text(&text).await {
                                  copied.set(true);
                                  widgets::browser::sleep_ms(1800).await;
                                  copied.set(false);
                              }
                          });
                      },
                      if copied() {
                          "{t(lang, \"course.code_copied\")}"
                      } else {
                          "{t(lang, \"course.code_copy\")}"
                      }
                  }
                  a {
                      href: "{raw_url}",
                      download: "{name}",
                      class: "px-2 py-0.5 rounded text-slate-300 hover:bg-slate-800 hover:text-white transition-colors",
                      "{t(lang, \"course.code_download\")}"
                  }
                  if let Some(on_fs) = on_fullscreen {
                      button {
                          r#type: "button",
                          class: "inline-flex items-center gap-1 px-2 py-0.5 rounded text-slate-300 hover:bg-slate-800 hover:text-white transition-colors cursor-pointer",
                          title: "{t(lang, \"course.code_fullscreen\")}",
                          onclick: move |_| on_fs.call(()),
                          svg {
                              class: "w-3.5 h-3.5",
                              fill: "none",
                              stroke: "currentColor",
                              view_box: "0 0 24 24",
                              "aria-hidden": "true",
                              path { stroke_linecap: "round", stroke_linejoin: "round", stroke_width: "2", d: "M4 8V4h4M20 8V4h-4M4 16v4h4M20 16v4h-4" }
                          }
                          span { class: "max-sm:hidden", "{t(lang, \"course.code_fullscreen\")}" }
                      }
                  }
              }
          }
          pre { class: "m-0! overflow-auto bg-[#1d1f21] px-4 py-3.5 {max_h_class}",
              code { class: "language-{code_lang} text-[13px] leading-relaxed text-slate-200", "{content}" }
          }
      }
  }
}

// ============================================================
// Download list
// ============================================================

#[component]
fn DownloadList(items: Vec<DownloadFile>) -> Element {
  rsx! {
      div { class: card_class("rounded-xl overflow-hidden"),
          div { class: "px-4 py-3 border-b border-border",
              h3 { class: "text-sm font-semibold text-slate-700 dark:text-slate-200", "下载附件" }
          }
          ul {
              for item in items.iter() {
                  li { class: "border-b last:border-b-0 border-slate-100 dark:border-slate-800/60",
                      a {
                          href: "{item.url}",
                          download: "{item.name}",
                          class: "flex items-center justify-between px-4 py-2.5 text-sm text-slate-700 dark:text-slate-300 hover:bg-slate-50 dark:hover:bg-slate-900/60 transition-colors",
                          span { class: "truncate", "📎 {item.name}" }
                          span { class: "text-xs text-slate-400 ml-3 flex-shrink-0",
                              "{format_size(item.size_bytes)}"
                          }
                      }
                  }
              }
          }
      }
  }
}

fn format_size(bytes: u64) -> String {
  const KB: u64 = 1024;
  const MB: u64 = KB * 1024;
  const GB: u64 = MB * 1024;
  if bytes >= GB {
    format!("{:.1} GB", bytes as f64 / GB as f64)
  } else if bytes >= MB {
    format!("{:.1} MB", bytes as f64 / MB as f64)
  } else if bytes >= KB {
    format!("{:.1} KB", bytes as f64 / KB as f64)
  } else {
    format!("{} B", bytes)
  }
}

// ============================================================
// /me/annotations　个人标注列表页（Feature 3）
// ============================================================

/// 个人标注列表页：拉取当前用户全部标注，按 (resource_kind, resource_path) 分组。
/// 点击可跳回原文位置（附带 #anno-{id}，由 annotations.js 负责闪烁该标注）。
#[component]
pub fn MyAnnotationsPage() -> Element {
  let res = use_resource(|| async move { list_my_annotations().await.unwrap_or_default() });
  let state = res.read().as_ref().cloned();
  rsx! {
      document::Meta { name: "robots", content: "noindex, nofollow" }
      section { class: "py-12 min-h-screen bg-[var(--color-bg)] transition-colors duration-300",
          LocalContainer {
              LocalSectionTitle {
                  title: "我的标注".to_string(),
                  subtitle: Some("按资源分组、按创建时间倒序".to_string())
              }
              match state {
                  None => rsx! {
                      div { class: "flex items-center justify-center py-20",
                          Spinner { size: SpinnerSize::Lg, class: "border-t-primary" }
                      }
                  },
                  Some(list) if list.is_empty() => rsx! {
                      div { class: "text-center text-slate-500 py-20",
                          p { class: "mb-2", "还没有任何标注。" }
                          p { class: "text-sm", "在文档 / 课程 / 博客页选中文本即可创建标注；如未登录请先登录。" }
                      }
                  },
                  Some(list) => rsx! {
                      div { class: "space-y-8 max-w-4xl mx-auto",
                          for group in group_annotations(list).into_iter() {
                              AnnotationGroupCard { group: group }
                          }
                      }
                  },
              }
          }
      }
  }
}

/// 一组 (kind, path) 下的标注
#[derive(Clone, PartialEq)]
struct AnnoGroup {
  kind: String,
  path: String,
  items: Vec<Annotation>,
}

/// 按 (kind, path) 分组，组内保持输入序。输入已按 created_at desc，因此输出也是。
fn group_annotations(list: Vec<Annotation>) -> Vec<AnnoGroup> {
  let mut groups: Vec<AnnoGroup> = Vec::new();
  for a in list {
    let key = (a.resource_kind.clone(), a.resource_path.clone());
    if let Some(g) = groups.iter_mut().find(|g| g.kind == key.0 && g.path == key.1) {
      g.items.push(a);
    } else {
      groups.push(AnnoGroup { kind: key.0, path: key.1, items: vec![a] });
    }
  }
  groups
}

/// 根据 (kind, path) 拼接原文跳转链接；带标注 id 时附 `#anno-{id}`。
/// 不用 block_id：它是顶层块序号，正文一改就指向别的块，而 annotations.js
/// 会按原文重新定位标注，闪烁该标注本身才准。
fn build_jump_url(kind: &str, path: &str, annotation_id: Option<i64>) -> String {
  let hash = annotation_id.map(|id| format!("#anno-{id}")).unwrap_or_default();
  match kind {
    "course" => format!("/course/{}{}", path, hash),
    "doc" => format!("/docs/{}{}", path, hash),
    "blog" => format!("/blog/{}{}", path, hash),
    _ => format!("/{}{}", path, hash),
  }
}

fn kind_badge(kind: &str) -> (&'static str, &'static str) {
  match kind {
    "course" => ("📚", "课程"),
    "doc" => ("📄", "文档"),
    "blog" => ("✍️", "博客"),
    _ => ("🔖", kind_label_fallback(kind)),
  }
}

fn kind_label_fallback(kind: &str) -> &'static str {
  match kind {
    "course" => "课程",
    "doc" => "文档",
    "blog" => "博客",
    _ => "资源",
  }
}

fn style_swatch_class(style: &str) -> &'static str {
  match style {
    "yellow" => "bg-yellow-300/60",
    "green" => "bg-green-400/60",
    "blue" => "bg-blue-400/60",
    "pink" => "bg-pink-400/60",
    "purple" => "bg-purple-400/60",
    "underline" => "underline decoration-2 underline-offset-2",
    "wavy" => "underline decoration-wavy decoration-2 underline-offset-2",
    "strikethrough" => "line-through decoration-2",
    _ => "bg-yellow-300/60",
  }
}

fn visibility_label(v: &str) -> (&'static str, &'static str) {
  match v {
    "public" => ("🌐", "公开"),
    "course-public" => ("📚", "课程内公开"),
    "doc-public" => ("📄", "文档内公开"),
    _ => ("🔒", "私密"),
  }
}

// ============================================================
// Tests — 纯函数单元测试（不需要 Dioxus 运行时 / DB）
// ============================================================

#[cfg(test)]
mod course_helpers_tests {
  use super::*;

  fn mk_anno(
    id: i64,
    kind: &str,
    path: &str,
    block_id: &str,
    style: &str,
    visibility: &str,
    author: Option<&str>,
  ) -> Annotation {
    Annotation {
      id,
      user_id: 1,
      resource_kind: kind.to_string(),
      resource_path: path.to_string(),
      block_id: block_id.to_string(),
      start_offset: 0,
      end_offset: 5,
      exact_text: "abcde".to_string(),
      prefix_text: None,
      suffix_text: None,
      style: style.to_string(),
      note: None,
      visibility: visibility.to_string(),
      created_at: "2026-01-01 00:00".to_string(),
      author_nickname: author.map(|s| s.to_string()),
    }
  }

  #[test]
  fn test_build_jump_url_per_kind() {
    assert_eq!(
      build_jump_url("course", "rust-basics/01-foo/02-bar", Some(3)),
      "/course/rust-basics/01-foo/02-bar#anno-3"
    );
    assert_eq!(
      build_jump_url("doc", "axum/basic/router", Some(1)),
      "/docs/axum/basic/router#anno-1"
    );
    assert_eq!(build_jump_url("blog", "welcome", Some(2)), "/blog/welcome#anno-2");
  }

  #[test]
  fn test_build_jump_url_without_annotation_no_hash() {
    assert_eq!(build_jump_url("course", "a/b/c", None), "/course/a/b/c");
    assert_eq!(build_jump_url("doc", "foo", None), "/docs/foo");
  }

  #[test]
  fn test_build_jump_url_unknown_kind_falls_back() {
    assert_eq!(build_jump_url("weird", "x/y", Some(9)), "/x/y#anno-9");
  }

  #[test]
  fn test_kind_badge_known_kinds() {
    let (icon, label) = kind_badge("course");
    assert_eq!(label, "课程");
    assert!(!icon.is_empty());
    assert_eq!(kind_badge("doc").1, "文档");
    assert_eq!(kind_badge("blog").1, "博客");
  }

  #[test]
  fn test_kind_badge_fallback() {
    let (_, label) = kind_badge("unknown");
    assert_eq!(label, "资源");
  }

  #[test]
  fn test_visibility_label_all_variants() {
    assert_eq!(visibility_label("public").1, "公开");
    assert_eq!(visibility_label("course-public").1, "课程内公开");
    assert_eq!(visibility_label("doc-public").1, "文档内公开");
    assert_eq!(visibility_label("private").1, "私密");
    // 未知取值归为私密
    assert_eq!(visibility_label("hacker-attempt").1, "私密");
  }

  #[test]
  fn test_style_swatch_class_known_styles() {
    assert_eq!(style_swatch_class("yellow"), "bg-yellow-300/60");
    assert_eq!(style_swatch_class("green"), "bg-green-400/60");
    assert_eq!(style_swatch_class("blue"), "bg-blue-400/60");
    assert_eq!(style_swatch_class("pink"), "bg-pink-400/60");
    assert_eq!(style_swatch_class("purple"), "bg-purple-400/60");
    assert!(style_swatch_class("underline").contains("underline"));
    assert!(style_swatch_class("wavy").contains("decoration-wavy"));
    assert!(style_swatch_class("strikethrough").contains("line-through"));
  }

  #[test]
  fn test_style_swatch_class_unknown_falls_back_to_yellow() {
    assert_eq!(style_swatch_class(""), "bg-yellow-300/60");
    assert_eq!(style_swatch_class("rainbow"), "bg-yellow-300/60");
  }

  #[test]
  fn test_group_annotations_preserves_input_order_within_group() {
    // 输入中同一资源的多条按 created_at desc 出现（这里用 id 递增模拟）
    let list = vec![
      mk_anno(3, "course", "a/01/01", "b3", "yellow", "private", None),
      mk_anno(2, "course", "a/01/01", "b1", "underline", "public", None),
      mk_anno(1, "doc", "axum/basic", "b1", "blue", "private", None),
    ];
    let groups = group_annotations(list);
    assert_eq!(groups.len(), 2);
    // 分组顺序：首次出现顺序 — course 在前
    assert_eq!(groups[0].kind, "course");
    assert_eq!(groups[0].path, "a/01/01");
    assert_eq!(groups[0].items.len(), 2);
    // 组内保持输入顺序
    assert_eq!(groups[0].items[0].id, 3);
    assert_eq!(groups[0].items[1].id, 2);
    assert_eq!(groups[1].kind, "doc");
    assert_eq!(groups[1].items[0].id, 1);
  }

  #[test]
  fn test_group_annotations_empty() {
    let groups = group_annotations(vec![]);
    assert!(groups.is_empty());
  }

  #[test]
  fn test_group_annotations_separates_different_paths_same_kind() {
    let list = vec![
      mk_anno(1, "doc", "a/x", "b1", "yellow", "private", None),
      mk_anno(2, "doc", "b/y", "b1", "yellow", "private", None),
      mk_anno(3, "doc", "a/x", "b2", "yellow", "private", None),
    ];
    let groups = group_annotations(list);
    assert_eq!(groups.len(), 2);
    // a/x 先出现，收集了 id 1 与 3
    let ax = groups.iter().find(|g| g.path == "a/x").unwrap();
    assert_eq!(ax.items.len(), 2);
    assert_eq!(ax.items[0].id, 1);
    assert_eq!(ax.items[1].id, 3);
    let by = groups.iter().find(|g| g.path == "b/y").unwrap();
    assert_eq!(by.items.len(), 1);
  }

  #[test]
  fn test_group_annotations_distinguishes_kind_when_path_collides() {
    // 同 path 但 kind 不同要分别在两个组里
    let list = vec![
      mk_anno(1, "course", "foo", "b1", "yellow", "private", None),
      mk_anno(2, "doc", "foo", "b1", "yellow", "private", None),
    ];
    let groups = group_annotations(list);
    assert_eq!(groups.len(), 2);
    assert_ne!(groups[0].kind, groups[1].kind);
  }

  #[test]
  fn test_code_file_dot_and_line_count() {
    assert_eq!(code_file_dot_class("rust"), "bg-orange-400");
    assert_eq!(code_file_dot_class("TOML"), "bg-amber-400");
    assert_eq!(code_file_dot_class("python"), "bg-sky-400");
    assert_eq!(code_file_dot_class("unknown"), "bg-slate-400");
    assert_eq!(code_line_count(""), 0);
    assert_eq!(code_line_count("a\nb\n"), 2);
    assert_eq!(code_line_count("a\nb"), 2);
  }
}

#[component]
fn AnnotationGroupCard(group: AnnoGroup) -> Element {
  let (icon, label) = kind_badge(&group.kind);
  let header_url = build_jump_url(&group.kind, &group.path, None);
  rsx! {
      div { class: card_class("rounded-2xl overflow-hidden"),
          // 资源头
          a { href: "{header_url}",
              class: "flex items-center justify-between gap-3 px-5 py-3 border-b border-slate-200 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-900/60 transition-colors",
              div { class: "flex items-center gap-2 min-w-0",
                  span { class: "text-base", "{icon}" }
                  span { class: "text-[10px] font-bold uppercase tracking-widest text-slate-400 dark:text-slate-500",
                      "{label}"
                  }
                  span { class: "text-sm font-medium text-slate-700 dark:text-slate-200 truncate",
                      "{group.path}"
                  }
              }
              span { class: "text-xs text-slate-400 dark:text-slate-500 flex-shrink-0",
                  "{group.items.len()} 条"
              }
          }
          // 标注条目
          ul {
              for anno in group.items.iter() {
                  AnnotationListItem {
                      kind: group.kind.clone(),
                      path: group.path.clone(),
                      anno: anno.clone(),
                  }
              }
          }
      }
  }
}

#[component]
fn AnnotationListItem(kind: String, path: String, anno: Annotation) -> Element {
  let url = build_jump_url(&kind, &path, Some(anno.id));
  let swatch = style_swatch_class(&anno.style);
  rsx! {
      li { class: "border-b last:border-b-0 border-slate-100 dark:border-slate-800/60",
          a { href: "{url}",
              class: "flex items-start gap-3 px-5 py-4 hover:bg-slate-50 dark:hover:bg-slate-900/60 transition-colors",
              // 颜色/样式快识
              span { class: "flex-shrink-0 w-2.5 h-2.5 rounded-full mt-1.5 {swatch}" }
              div { class: "flex-1 min-w-0",
                  // 选中文本快照
                  blockquote { class: "text-sm text-slate-800 dark:text-slate-100 leading-relaxed line-clamp-3 border-l-2 border-slate-300 dark:border-slate-700 pl-3",
                      "{anno.exact_text}"
                  }
                  if let Some(note) = anno.note.as_ref() {
                      if !note.is_empty() {
                          p { class: "mt-2 text-xs text-slate-500 dark:text-slate-400 italic",
                              "📝 {note}"
                          }
                      }
                  }
                  div { class: "mt-2 flex items-center gap-3 text-[11px] text-slate-400 dark:text-slate-500 flex-wrap",
                      span { "{anno.created_at}" }
                      span { "·" }
                      span { "{anno.style}" }
                      span { "·" }
                      span { class: "truncate", "#{anno.block_id}" }
                      {
                          let (icon, label) = visibility_label(&anno.visibility);
                          rsx! {
                              span { "·" }
                              Badge { variant: BadgeVariant::Secondary, class: "px-1.5 text-[11px] font-normal", "{icon} {label}" }
                          }
                      }
                      if let Some(name) = anno.author_nickname.as_ref() {
                          span { "·" }
                          span { class: "text-slate-500 dark:text-slate-400",
                              "作者: {name}"
                          }
                      }
                  }
              }
              span { class: "flex-shrink-0 self-center text-primary text-sm",
                  "跳转 →"
              }
          }
      }
  }
}

#[cfg(test)]
mod tests {
  use super::course_card_price_badge;
  use crate::pricing::Region;
  use crate::server::CourseSummary;

  fn summary(tier: &str, price: i64, currency: &str, price_usd: Option<i64>) -> CourseSummary {
    CourseSummary {
      slug: "demo".to_string(),
      title: "Demo Course".to_string(),
      description: String::new(),
      cover: None,
      tags: Vec::new(),
      level: None,
      order: 1,
      chapter_count: 1,
      lesson_count: 3,
      access_tier: tier.to_string(),
      price,
      currency: currency.to_string(),
      price_usd,
    }
  }

  #[test]
  fn course_card_price_badge_respects_tier_and_region() {
    let free = summary("free", 0, "CNY", None);
    assert_eq!(course_card_price_badge(&free, Region::Mainland), None);
    assert_eq!(course_card_price_badge(&free, Region::Overseas), None);

    let paid_dual = summary("paid", 9900, "CNY", Some(1900));
    assert_eq!(course_card_price_badge(&paid_dual, Region::Mainland).as_deref(), Some("¥99"));
    assert_eq!(course_card_price_badge(&paid_dual, Region::Overseas).as_deref(), Some("$19"));

    let paid_usd_only = summary("paid", 0, "CNY", Some(2900));
    assert_eq!(course_card_price_badge(&paid_usd_only, Region::Overseas).as_deref(), Some("$29"));

    let paid_zero = summary("paid", 0, "CNY", None);
    assert_eq!(course_card_price_badge(&paid_zero, Region::Mainland), None);

    let pro = summary("pro", 0, "CNY", None);
    assert_eq!(course_card_price_badge(&pro, Region::Overseas).as_deref(), Some("Pro"));
  }
}
