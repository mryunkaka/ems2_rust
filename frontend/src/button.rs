use dioxus::prelude::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonVariant {
    #[default]
    Default,
    Destructive,
    Warning,
    Success,
    Outline,
    Secondary,
    Ghost,
    Link,
}

impl ButtonVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Destructive => "destructive",
            Self::Warning => "warning",
            Self::Success => "success",
            Self::Outline => "outline",
            Self::Secondary => "secondary",
            Self::Ghost => "ghost",
            Self::Link => "link",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonSize {
    #[default]
    Default,
    Sm,
    Lg,
    Icon,
    IconSm,
    IconXs,
}

impl ButtonSize {
    fn class(self) -> &'static str {
        match self {
            Self::Default => "default-size",
            Self::Sm => "sm",
            Self::Lg => "lg",
            Self::Icon => "icon",
            Self::IconSm => "icon-sm",
            Self::IconXs => "icon-xs",
        }
    }
}

#[component]
pub fn Button(
    #[props(into, optional)] class: Option<String>,
    #[props(into, optional)] id: Option<String>,
    #[props(default)] variant: ButtonVariant,
    #[props(default)] size: ButtonSize,
    #[props(default)] disabled: bool,
    #[props(default)] full_width: bool,
    #[props(default = "button")] button_type: &'static str,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
    #[props(default)] onpointerdown: Option<EventHandler<PointerEvent>>,
    #[props(default)] onpointerup: Option<EventHandler<PointerEvent>>,
    #[props(default)] onpointerleave: Option<EventHandler<PointerEvent>>,
    #[props(default)] onpointercancel: Option<EventHandler<PointerEvent>>,
    #[props(into, optional)] aria_label: Option<String>,
    #[props(into, optional)] title: Option<String>,
    children: Element,
) -> Element {
    let full_class = if full_width { " ru-button--full" } else { "" };
    let custom_class = class.unwrap_or_default();
    let id = id.unwrap_or_default();
    let aria_label = aria_label.unwrap_or_default();
    let title = title.unwrap_or_default();
    let button_class = format!(
        "ru-button ru-button--{} ru-button--{}{full_class} {custom_class}",
        variant.class(),
        size.class(),
    );
    rsx! {
        button {
            id: if id.is_empty() { None } else { Some(id.as_str()) },
            class: "{button_class}",
            r#type: button_type,
            disabled,
            "aria-label": if aria_label.is_empty() { None } else { Some(aria_label.as_str()) },
            title: if title.is_empty() { None } else { Some(title.as_str()) },
            onclick: move |event| {
                if let Some(onclick) = onclick {
                    onclick.call(event);
                }
            },
            onpointerdown: move |event| {
                if let Some(handler) = onpointerdown {
                    handler.call(event);
                }
            },
            onpointerup: move |event| {
                if let Some(handler) = onpointerup {
                    handler.call(event);
                }
            },
            onpointerleave: move |event| {
                if let Some(handler) = onpointerleave {
                    handler.call(event);
                }
            },
            onpointercancel: move |event| {
                if let Some(handler) = onpointercancel {
                    handler.call(event);
                }
            },
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ButtonSize, ButtonVariant};

    #[test]
    fn button_variants_match_rust_ui_component_names() {
        assert_eq!(ButtonVariant::Default.class(), "default");
        assert_eq!(ButtonVariant::Destructive.class(), "destructive");
        assert_eq!(ButtonVariant::Warning.class(), "warning");
        assert_eq!(ButtonVariant::Success.class(), "success");
        assert_eq!(ButtonVariant::Outline.class(), "outline");
        assert_eq!(ButtonVariant::Secondary.class(), "secondary");
        assert_eq!(ButtonVariant::Ghost.class(), "ghost");
        assert_eq!(ButtonVariant::Link.class(), "link");
    }

    #[test]
    fn button_sizes_include_text_and_icon_controls() {
        assert_eq!(ButtonSize::Default.class(), "default-size");
        assert_eq!(ButtonSize::Sm.class(), "sm");
        assert_eq!(ButtonSize::Lg.class(), "lg");
        assert_eq!(ButtonSize::Icon.class(), "icon");
        assert_eq!(ButtonSize::IconSm.class(), "icon-sm");
        assert_eq!(ButtonSize::IconXs.class(), "icon-xs");
    }
}
