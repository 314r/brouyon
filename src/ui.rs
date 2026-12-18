use crate::{
    icons,
    look::MAC,
    macos,
    theme::{Appearance, Corners, Theme},
    title_bar::BAR_HEIGHT,
};
use rune::{Color, El, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::ScrollBarStyle;

pub const BAR_BUTTON_HEIGHT: f32 = 1.875;
pub const TAB_PADDING: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Outline,
    Secondary,
    Danger,
}

#[derive(Clone, Copy, Debug)]
pub struct Ui<'a> {
    pub rem: f32,
    pub theme: &'a Theme,
    pub corners: Corners,
}

impl<'a> Ui<'a> {
    pub fn new(rem: f32, theme: &'a Theme, corners: Corners) -> Self {
        Self {
            rem,
            theme,
            corners,
        }
    }

    pub fn version(&self) -> (u32, [u32; 3], Theme) {
        (self.rem.to_bits(), self.corners.bits(), *self.theme)
    }

    pub fn rems(&self, n: f32) -> f32 {
        n * self.rem
    }

    pub fn font(&self, rem_mult: f32) -> TextStyle {
        let size = self.rems(rem_mult);
        TextStyle::new(size, 400.0).mono().lh(size * 1.5)
    }

    pub fn font_bold(&self, rem_mult: f32) -> TextStyle {
        let size = self.rems(rem_mult);
        TextStyle::new(size, 700.0).mono().lh(size * 1.5)
    }

    pub fn bar_inset(&self) -> f32 {
        (self.rems(BAR_HEIGHT) - 1.0 - self.rems(BAR_BUTTON_HEIGHT)) / 2.0
    }

    pub fn bar_button_radius(&self) -> f32 {
        if MAC {
            (macos::WINDOW_CORNER - self.bar_inset()).max(0.0)
        } else {
            self.corners.md
        }
    }

    pub fn scroll_bar(&self) -> ScrollBarStyle {
        let t = self.theme;
        ScrollBarStyle::neutral(t.appearance == Appearance::Dark)
            .thumb(t.foreground.alpha(0.35))
            .thumb_hover(t.foreground.alpha(0.55))
            .thumb_press(t.foreground.alpha(0.70))
            .width(self.rems(0.25))
            .hover_width(self.rems(0.375))
    }

    pub fn button_base(
        &self,
        key: impl Into<String>,
        label: &str,
        variant: ButtonVariant,
        selected: bool,
        disabled: bool,
    ) -> El {
        let t = self.theme;
        let fg = match variant {
            ButtonVariant::Outline | ButtonVariant::Secondary => t.foreground,
            ButtonVariant::Danger => t.danger,
        };
        let border_color = match variant {
            ButtonVariant::Outline => t.control_border(),
            ButtonVariant::Secondary | ButtonVariant::Danger => Color::TRANSPARENT,
        };
        let fill = if selected {
            t.selected_fill()
        } else {
            Color::TRANSPARENT
        };
        let mut b = row()
            .key(key)
            .role("button")
            .center_y()
            .py(self.rems(0.375))
            .px(self.rems(0.625))
            .gap(self.rems(0.5))
            .radius(self.corners.md)
            .border(1.0, border_color)
            .fill(fill);

        if !label.is_empty() {
            b = b.label(label);
        }

        if disabled {
            b = b.disabled(true).opacity(0.45);
        } else {
            b = b
                .focusable(true)
                .hover_fill(t.hover_fill())
                .hover_border(t.focus_border())
                .press_fill(t.pressed_fill());
        }

        if !label.is_empty() {
            b = b.child(text(label).font(self.font(0.75)).color(fg));
        }
        b
    }

    pub fn icon_button(
        &self,
        key: impl Into<String>,
        glyph: &'static Icon,
        a11y_label: &str,
        tooltip: &str,
        bar_sized: bool,
    ) -> El {
        let t = self.theme;
        let mut b = row()
            .key(key)
            .role("button")
            .label(a11y_label)
            .focusable(true)
            .center()
            .px(self.rems(0.625))
            .py(self.rems(0.375))
            .radius(if bar_sized {
                self.bar_button_radius()
            } else {
                self.corners.md
            })
            .border(1.0, Color::TRANSPARENT)
            .fill(Color::TRANSPARENT)
            .hover_fill(t.hover_fill())
            .hover_border(t.focus_border())
            .press_fill(t.pressed_fill())
            .child(icon(glyph, self.rems(1.0)).color(t.foreground));

        if bar_sized {
            b = b.h(self.rems(BAR_BUTTON_HEIGHT));
        }
        if !tooltip.is_empty() {
            b = b.help(tooltip);
        }
        b
    }

    pub fn icon_label_button(
        &self,
        key: impl Into<String>,
        glyph: &'static Icon,
        label: &str,
    ) -> El {
        let fg = self.theme.foreground;
        self.button_base(key, "", ButtonVariant::Outline, false, false)
            .label(label)
            .child(icon(glyph, self.rems(0.875)).color(fg))
            .child(text(label).font(self.font(0.75)).color(fg))
    }

    pub fn dialog_button(&self, key: impl Into<String>, label: &str, variant: ButtonVariant) -> El {
        let t = self.theme;
        let fg = match variant {
            ButtonVariant::Danger => t.danger,
            ButtonVariant::Outline | ButtonVariant::Secondary => t.foreground,
        };
        let border = match variant {
            ButtonVariant::Danger => t.danger,
            ButtonVariant::Outline | ButtonVariant::Secondary => t.control_border(),
        };
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .center()
            .py(self.rems(0.375))
            .px(self.rems(0.625))
            .radius(self.corners.md)
            .border(1.0, border)
            .fill(Color::TRANSPARENT)
            .hover_fill(t.hover_fill())
            .press_fill(t.pressed_fill())
            .child(text(label).font(self.font(0.75)).color(fg))
    }

    pub fn panel_tab(
        &self,
        key: &'static str,
        label: &'static str,
        count: usize,
        selected: bool,
        enabled: bool,
    ) -> El {
        let t = self.theme;
        let label_color = if selected { t.bright } else { t.secondary };
        let mut tab = row()
            .key(key)
            .role("tab")
            .label(format!("{label}, {count}"))
            .a11y_selected(selected)
            .h_full()
            .center_y()
            .px(self.rems(TAB_PADDING))
            .gap(self.rems(0.375))
            .child(
                text(label.to_uppercase())
                    .key(format!("{key}-label"))
                    .font(self.font_bold(0.6875))
                    .color(label_color),
            );

        if !enabled {
            tab = tab.disabled(true).opacity(0.45);
        } else {
            tab = tab.focusable(true);
            if !selected {
                tab = tab.hover_fill(t.hover_fill());
            }
        }

        if count > 0 {
            tab = tab.child(
                text(count.to_string())
                    .key(format!("{key}-count"))
                    .font(self.font(0.6875))
                    .color(t.secondary),
            );
        }

        if selected {
            tab = tab.child(
                el().key(format!("{key}-underline"))
                    .absolute(0.0, self.rems(BAR_HEIGHT) - 2.0)
                    .w_full()
                    .h(2.0)
                    .fill(t.accent),
            );
        }

        tab
    }

    pub fn dialog_popup(&self, key: &str, width_rem: f32) -> El {
        let t = self.theme;
        col()
            .key(key)
            .w(self.rems(width_rem))
            .max_w(self.rems(width_rem))
            .padding(self.rems(1.125))
            .gap(self.rems(0.875))
            .radius(self.corners.md)
            .border(1.0, t.border)
            .fill(t.background)
    }

    pub fn dialog_title(&self, title: &str) -> El {
        text(title)
            .font(self.font_bold(1.0))
            .color(self.theme.foreground)
    }

    pub fn dialog_description(&self, desc: &str) -> El {
        text(desc)
            .font(self.font(0.75))
            .color(self.theme.secondary)
            .wrap()
    }

    pub fn menu_row(&self, key: impl Into<String>, label: &str, checked: bool) -> El {
        let t = self.theme;
        let check_slot = if checked {
            icon(&icons::CHECK, self.rems(0.875)).color(t.accent)
        } else {
            el().size(self.rems(0.875), self.rems(0.875))
        };
        row()
            .key(key)
            .role("menuitem")
            .label(label)
            .focusable(true)
            .center_y()
            .w_full()
            .px(self.rems(0.625))
            .py(self.rems(0.375))
            .gap(self.rems(0.5))
            .radius(self.corners.sm)
            .fill(Color::TRANSPARENT)
            .hover_fill(t.hover_fill())
            .press_fill(t.pressed_fill())
            .child(check_slot)
            .child(text(label).font(self.font(0.75)).color(t.foreground))
    }

    pub fn menu_surface(&self, key: &str) -> El {
        let t = self.theme;
        col()
            .key(key)
            .padding(self.rems(0.25))
            .gap(self.rems(0.125))
            .radius(self.corners.md)
            .border(1.0, t.border)
            .fill(t.background)
    }

    pub fn heading(&self, title: &str) -> El {
        text(title.to_uppercase())
            .font(self.font_bold(0.6875))
            .color(self.theme.secondary)
    }

    pub fn description(&self, body: &str) -> El {
        text(body)
            .font(self.font(0.75))
            .color(self.theme.secondary)
            .wrap()
    }
}
