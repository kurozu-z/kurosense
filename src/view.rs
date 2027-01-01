use super::*;
#[path = "ui_advanced.rs"]
mod advanced;
#[path = "ui_profiles_view.rs"]
mod profiles_view;
#[path = "ui_mods.rs"]
pub(super) mod mods;
fn stick_number(frame: &Value, axis: usize) -> String {
    if frame["online"] == false || axis >= 4 {
        return "-".to_owned();
    }
    let shown = frame["stick_readout"][axis].as_i64()
        .filter(|n| (-128..=127).contains(n));
    let raw = frame["state"]["axes"][axis].as_i64()
        .filter(|n| (0..=255).contains(n)).map(|n| n - 128);
    shown.or(raw).map(|n| n.to_string()).unwrap_or_else(|| "-".to_owned())
}
type C = Color32;
const WHITE: C = C::from_rgb(244, 246, 251);
const MUTE: C = C::from_rgb(167, 177, 192);
const SOFT: C = C::from_rgb(149, 192, 255);
const GREEN: C = C::from_rgb(131, 234, 193);
const INK: C = C::from_rgb(11, 22, 39);
fn tint(a: u8) -> C {
    C::from_white_alpha(a)
}
struct View<'a> {
    ui: &'a mut Ui,
    k: f32,
    base: Pos2,
}
impl View<'_> {
    fn p(&self) -> &Painter {
        self.ui.painter()
    }
    fn xy(&self, x: f32, y: f32) -> Pos2 {
        self.base + vec2(x, y) * self.k
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.xy(x, y), vec2(w, h) * self.k)
    }
    fn boxy(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: C) {
        self.p().rect_filled(self.rect(x, y, w, h), self.k * r, c);
    }
    fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: C) {
        self.p().rect_stroke(
            self.rect(x, y, w, h),
            self.k * r,
            Stroke::new(self.k, c),
            StrokeKind::Inside,
        );
    }
    fn glass(&self, x: f32, y: f32, w: f32, h: f32) {
        self.boxy(x, y, w, h, 12., C::from_rgb(28, 32, 40));
        self.stroke(x, y, w, h, 12., tint(19));
    }
    fn dot(&self, x: f32, y: f32, r: f32, c: C) {
        self.p().circle_filled(self.xy(x, y), r * self.k, c);
    }
    fn line(&self, a: f32, b: f32, x: f32, y: f32, width: f32, c: C) {
        self.p().line_segment(
            [self.xy(a, b), self.xy(x, y)],
            Stroke::new(width * self.k, c),
        );
    }
    fn font(&self, size: f32, bold: bool) -> FontId {
        FontId::new(
            size * self.k,
            if bold {
                FontFamily::Name("bold".into())
            } else {
                FontFamily::Proportional
            },
        )
    }
    fn text(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        let t = t.to_string();
        self.raw_text(x, y, size, crate::i18n::tr(&t), c);
    }
    // User-supplied names and values are data, not localization keys.
    pub(super) fn raw_text(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        self.p().text(
            self.xy(x, y),
            Align2::LEFT_CENTER,
            t.to_string(),
            self.font(size, size >= 16.),
            c,
        );
    }
    fn mid(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        let t = t.to_string();
        self.raw_mid(x, y, size, crate::i18n::tr(&t), c);
    }
    pub(super) fn raw_mid(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        self.p().text(
            self.xy(x, y),
            Align2::CENTER_CENTER,
            t.to_string(),
            self.font(size, true),
            c,
        );
    }
    fn end(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        let t = t.to_string();
        self.raw_end(x, y, size, crate::i18n::tr(&t), c);
    }
    pub(super) fn raw_end(&self, x: f32, y: f32, size: f32, t: impl ToString, c: C) {
        self.p().text(
            self.xy(x, y),
            Align2::RIGHT_CENTER,
            t.to_string(),
            self.font(size, false),
            c,
        );
    }
    fn hit(&self, x: f32, y: f32, w: f32, h: f32) -> Response {
        self.ui
            .interact(
                self.rect(x, y, w, h),
                Id::new((x as i32, y as i32, w as i32)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
    }
    fn btn(&self, x: f32, y: f32, w: f32, t: &str, primary: bool, enabled: bool) -> bool {
        let hover = if enabled {
            Some(self.hit(x, y, w, 40.))
        } else {
            None
        };
        let hot = hover.as_ref().is_some_and(|r| r.hovered());
        self.boxy(
            x,
            y,
            w,
            40.,
            8.,
            if !enabled {
                tint(7)
            } else if primary {
                if hot {
                    WHITE
                } else {
                    SOFT
                }
            } else if hot {
                tint(38)
            } else {
                tint(18)
            },
        );
        self.mid(
            x + w / 2.,
            y + 19.,
            14.,
            t,
            if !enabled {
                C::from_gray(126)
            } else if primary {
                INK
            } else {
                WHITE
            },
        );
        hover.is_some_and(|r| r.clicked())
    }
    fn bar(&self, x: f32, y: f32, w: f32, value: f32, c: C) {
        self.boxy(x, y, w, 6., 3., tint(24));
        if value > 0. {
            self.boxy(x, y, w * value.min(1.), 6., 3., c)
        }
    }
    fn slider(&self, x: f32, y: f32, w: f32, t: &str, v: &mut u8, min: u8, max: u8) {
        let r = self
            .ui
            .interact(
                self.rect(x - 6., y + 12., w + 12., 30.),
                Id::new(("s", x as i32, y as i32)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if let Some(pos) = r.interact_pointer_pos() {
            *v = min
                + (((pos.x - self.xy(x, y).x) / (w * self.k)).clamp(0., 1.) * (max - min) as f32)
                    .round() as u8
        }
        *v = (*v).clamp(min, max);
        let z = (*v - min) as f32 / (max - min) as f32;
        self.text(x, y, 14., t, MUTE);
        self.end(x + w, y, 15., *v, WHITE);
        self.bar(x, y + 24., w, z, SOFT);
        self.dot(x + w * z, y + 27., 7., WHITE);
    }
    fn icon(&self, x: f32, y: f32, id: usize, c: C) {
        let seg = |a: f32, b: f32, d: f32, e: f32| self.line(x + a, y + b, x + d, y + e, 1.7, c);
        match id {
            0 => {
                self.stroke(x - 10., y - 7., 20., 14., 6., c);
                seg(-7., 0., -1., 0.);
                seg(-4., -3., -4., 3.);
                self.dot(x + 4., y + 1., 1.3, c);
                self.dot(x + 6., y - 2., 1.3, c)
            }
            1 => {
                for (i, m) in [-3., 4., -1.].into_iter().enumerate() {
                    let d = i as f32 * 7. - 7.;
                    seg(-9., d, 9., d);
                    self.dot(x + m, y + d, 3., c)
                }
            }
            2 => {
                for (a, b, d, e) in [
                    (-7., -6., 5., 6.),
                    (5., 6., 0., 10.),
                    (0., 10., 0., -10.),
                    (0., -10., 5., -6.),
                    (5., -6., -7., 6.),
                ] {
                    seg(a, b, d, e)
                }
            }
            4 => {
                for (a, b, d, e) in [
                    (-9., -5., 0., -10.),
                    (0., -10., 9., -5.),
                    (9., -5., 9., 5.),
                    (9., 5., 0., 10.),
                    (0., 10., -9., 5.),
                    (-9., 5., -9., -5.),
                    (-9., -5., 0., 0.),
                    (0., 0., 9., -5.),
                    (0., 0., 0., 10.),
                ] {
                    seg(a, b, d, e)
                }
            }
            5 => {
                seg(-9.,-3.,-5.,-3.);seg(-5.,-3.,0.,-8.);seg(0.,-8.,0.,8.);seg(0.,8.,-5.,3.);seg(-5.,3.,-9.,3.);seg(-9.,3.,-9.,-3.);
                seg(4.,-5.,7.,-2.);seg(7.,-2.,7.,2.);seg(7.,2.,4.,5.);
            }
            6 => {
                self.p().circle_stroke(self.xy(x,y),5.*self.k,Stroke::new(1.5*self.k,c));
                for (a,b,d,e) in [(0.,-10.,0.,-7.),(0.,7.,0.,10.),(-10.,0.,-7.,0.),(7.,0.,10.,0.),(-7.,-7.,-5.,-5.),(5.,5.,7.,7.),(7.,-7.,5.,-5.),(-5.,5.,-7.,7.)]{seg(a,b,d,e);}
            }
            7 => {
                self.stroke(x-9.,y-7.,18.,16.,4.,c);seg(-6.,-2.,6.,-2.);seg(-6.,3.,3.,3.);
            }
            8 => {
                self.p().circle_stroke(self.xy(x,y),7.*self.k,Stroke::new(1.5*self.k,c));
                self.p().circle_stroke(self.xy(x,y),3.*self.k,Stroke::new(1.5*self.k,c));
                for(a,b,d,e)in[(0.,-10.,0.,-7.),(0.,7.,0.,10.),(-10.,0.,-7.,0.),(7.,0.,10.,0.)]{seg(a,b,d,e);}
            }
            9 => {
                self.stroke(x-9.,y-8.,18.,16.,3.,c);
                seg(-9.,-3.,9.,-3.);seg(0.,-8.,0.,8.);
                seg(-4.,-11.,4.,-11.);seg(-1.,-11.,-1.,-8.);
            }
            _ => {
                seg(-10., 0., -5., 0.);
                seg(-5., 0., -2., -8.);
                seg(-2., -8., 2., 8.);
                seg(2., 8., 5., 0.);
                seg(5., 0., 10., 0.)
            }
        }
    }
}
impl App {
    pub(super) fn paint(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let k = (area.width() / 1040.).min(area.height() / 684.);
        let mut v = View {
            ui,
            k,
            base: area.center() - vec2(520., 342.) * k,
        };
        v.p().rect_filled(area, 12., C::from_rgb(16, 19, 25));
        let drag = v.ui.interact(v.rect(0., 0., 926., 49.), Id::new("drag"), Sense::drag());
        if drag.drag_started() {
            v.ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        if v.hit(946., 8., 34., 32.).clicked() {
            v.ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true))
        }
        if v.hit(988., 8., 34., 32.).clicked() {
            self.request_close(v.ui.ctx())
        }
        v.line(957., 24., 969., 24., 1.5, MUTE);
        v.line(1000., 19., 1010., 29., 1.5, MUTE);
        v.line(1000., 29., 1010., 19., 1.5, MUTE);
        v.boxy(0., 0., 224., 684., 12., C::from_rgb(21, 24, 31));
        v.line(223., 0., 223., 684., 1., tint(19));
        v.p().image(self.brand.id(), v.rect(34.,38.,40.,40.),
            Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)), WHITE);
        v.text(84., 57., 22., "KuroSense", WHITE);
        let nav=[(0,"Геймпад"),(1,"Триггеры"),(2,"Подключение"),(3,"Диагностика"),(4,"Движение"),
            (5,"Звук и отдача"),(6,"Подсветка"),(7,"Профили"),(9,"Моды"),(8,"Настройки")];
        for (row,(page,t)) in nav.into_iter().enumerate(){
            let y=104.+row as f32*43.5;
            let r=v.hit(28.,y,184.,40.);
            if r.clicked()&&!self.smoke&&self.page!=page{
                if self.page==9{self.mods.close();}
                self.page=page;
                if page==9{self.mods.open();}
            }
            let on=page==self.page;
            if on||r.hovered(){v.boxy(28.,y,184.,40.,8.,if on{C::from_rgba_unmultiplied(112,168,255,36)}else{tint(12)});}
            v.icon(53.,y+20.,page,if on{SOFT}else{MUTE});
            v.text(76.,y+20.,15.,t,if on{WHITE}else{MUTE});
        }
        let online = self.frame["online"] == true;
        let bt = self.frame["bt"] == true;
        let xb = self.emulation() != "none";
        let can = online && self.frame["writable"] == true;
        let live = self.active() && self.status["usb"] == true;
        let mode = if xb {
            if self.emulation()=="ds4" {"DualShock 4"} else {"Xbox 360"}
        } else if live {
            "Виртуальный USB"
        } else if self.active() {
            "Запуск USB"
        } else if !online {
            "Нет подключения"
        } else if bt {
            "Bluetooth"
        } else {
            "USB"
        };
        v.line(34., 548., 205., 548., 1., tint(22));
        v.dot(42., 578., 4., if online || live { GREEN } else { MUTE });
        v.text(55., 578., 15., mode, WHITE);
        v.text(
            37.,
            610.,
            13.,
            if self.status["ready"] == true {
                "Служба vDS работает"
            } else if self.status["svc"] == 4 {
                if self.status["virtualUsb"] == true {
                    "USB/IP подключён"
                } else {
                    "vDS · нет доступа"
                }
            } else if self.status["installed"] == true {
                "vDS не запущена"
            } else {
                "vDS не установлена"
            },
            MUTE,
        );
        v.text(37., 644., 12., concat!("KuroSense   /   ", env!("CARGO_PKG_VERSION")), MUTE);
        v.text(
            250.,
            60.,
            29.,
            ["Мой геймпад","Адаптивные курки","Подключение","Диагностика","Тест движения","Звук и отдача","Подсветка","Профили","Настройки","Игровые моды"][self.page],
            WHITE,
        );
        if let Some(n) = self.frame["state"]["battery"].as_u64() {
            v.stroke(860., 52., 28., 14., 4., MUTE);
            v.boxy(889., 56., 3., 6., 1., MUTE);
            v.boxy(
                863.,
                55.,
                22. * n as f32 / 100.,
                8.,
                2.,
                if n > 15 { GREEN } else { Color32::LIGHT_RED },
            );
            v.text(902., 58., 15., format!("{n}%"), WHITE)
        }
        match self.page {
            0 => self.home(&v, can, bt, xb),
            1 => self.effects(&v, can),
            2 => self.connect(&v, xb, online),
            3 => if self.adv.diag_tab==1{self.telemetry_page(&v)}else{self.diagnostics(&v)},
            4 => self.motion(&v, online),
            5 => self.audio_page(&v,can,bt,xb),
            6 => self.lights_page(&v,can),
            7 => self.profiles_page(&mut v),
            9 => self.mods_page(&mut v),
            _ => self.settings_page(&mut v),
        }
        if Instant::now() < self.until {
            let mut text = crate::i18n::tr(&self.message).into_owned();
            while v
                .p()
                .layout_no_wrap(text.clone(), v.font(13., true), WHITE)
                .size()
                .x
                > 720. * k
            {
                text.pop();
            }
            v.raw_text(252., 85., 13., text, SOFT)
        }
    }
    fn home(&mut self, v: &View, can: bool, bt: bool, xb: bool) {
        let s = &self.frame["state"];
        let on = !s.is_null();
        let c = C::from_rgb(self.color[0], self.color[1], self.color[2]);
        v.glass(250., 100., 765., 316.);
        v.text(
            276.,
            132.,
            19.,
            if self.frame["edge"] == true {
                "DualSense Edge"
            } else {
                "DualSense"
            },
            WHITE,
        );
        v.end(
            986.,
            132.,
            14.,
            if !on {
                "Нажми PS для подключения"
            } else if self.frame["manual"] == true {
                "Ручной профиль"
            } else if xb {
                "Режим XInput"
            } else {
                "Управление из игры"
            },
            MUTE,
        );
        for (i, x) in [278., 865.].into_iter().enumerate() {
            let value = s[if i == 0 { "lt" } else { "rt" }]
                .as_f64()
                .unwrap_or_default() as f32
                / 255.;
            v.text(x, 214., 18., if i == 0 { "L2" } else { "R2" }, WHITE);
            v.end(
                x + 121.,
                214.,
                15.,
                if on {
                    format!("{:.0}%", value * 100.)
                } else {
                    "—".into()
                },
                SOFT,
            );
            v.bar(x, 237., 121., value, SOFT);
            let axis = |j: usize| stick_number(&self.frame, i * 2 + j);
            v.text(
                x,
                282.,
                14.,
                if i == 0 {
                    "Левый стик"
                } else {
                    "Правый стик"
                },
                MUTE,
            );
            // Separate right-aligned value columns: minus signs or 3-digit values
            // don't move the axis labels (or the neighboring coordinate).
            v.text(x, 309., 14., "X", MUTE);
            v.end(x + 51., 309., 14., axis(0), WHITE);
            v.text(x + 66., 309., 14., "Y", MUTE);
            v.end(x + 121., 309., 14., axis(1), WHITE);
        }
        crate::pad::draw(v.p(), v.xy(632., 263.), v.k * 1.19, s, c, self.lighting.players);
        v.glass(250., 434., 373., 219.);
        v.text(274., 460., 19., "Подсветка", WHITE);
        let manual = self.lighting.manual();
        v.dot(518., 460., 3.2, if manual { GREEN } else { MUTE });
        v.end(599., 460., 12., if manual { "Вручную" } else { "Игра" }, MUTE);
        for (i, rgb) in [
            [186, 146, 255],
            [118, 162, 255],
            [76, 219, 229],
            [125, 232, 169],
            [255, 181, 100],
            [253, 119, 163],
            [237, 237, 251],
            [0, 0, 0],
        ]
        .into_iter()
        .enumerate()
        {
            let x = 289. + i as f32 * 42.;
            let title = if i == 7 { "Выключить RGB".into() }
                else { format!("#{:02X}{:02X}{:02X}",rgb[0],rgb[1],rgb[2]) };
            if v.hit(x - 17., 476., 34., 32.).on_hover_text(crate::i18n::tr(&title).into_owned()).clicked() {
                self.color = rgb;
                self.remember_light_selection();
            }
            if self.color == rgb {
                v.p().circle_stroke(v.xy(x, 492.), 14.5*v.k, Stroke::new(1.5*v.k, WHITE));
            }
            v.dot(x, 492., 10.5, C::from_rgb(rgb[0], rgb[1], rgb[2]));
            if i == 7 {
                v.line(x - 5., 497., x + 5., 487., 1.4, MUTE);
            }
        }
        v.text(275., 518., 12.,
            if self.color == [0;3] { "RGB выключен".into() }
            else { format!("#{:02X}{:02X}{:02X}",self.color[0],self.color[1],self.color[2]) },
            MUTE);
        v.text(274., 550., 14., "Индикаторы игрока", WHITE);
        for i in 0..5 {
            let x = 460. + i as f32 * 27.;
            let r = v.hit(x, 536., 24., 28.).on_hover_text(crate::i18n::tr(&format!("Белый индикатор {}",i+1)).into_owned());
            if r.clicked() {
                self.player_mask ^= 1 << i;
                self.remember_light_selection();
            }
            let on = self.player_mask & (1 << i) != 0;
            v.boxy(x,536.,24.,28.,6.,if r.hovered() {tint(34)} else {tint(13)});
            v.stroke(x,536.,24.,28.,6.,if on {tint(45)} else {tint(20)});
            v.boxy(x+9.,543.,6.,14.,3.,if on {WHITE} else {C::from_rgb(70,77,90)});
        }
        let lights_ready = (can && !self.operation_busy()) || self.input_smoke;
        if v.btn(274., 576., 157., "Применить", true, lights_ready) {
            self.apply_lighting();
        }
        if v.btn(442., 576., 157., "Отдать игре", false, manual && !self.operation_busy()) {
            self.release_lighting();
        }
        let status = if !manual {
            "Выбор сохранён · управляет игра"
        } else if self.lighting != self.draft_lighting() {
            "Выбор сохранён · не применён"
        } else if self.frame["lighting_error"].is_string() {
            "Сохранено · ошибка применения"
        } else if self.frame["lighting_pending"] == true || (!can && !self.input_smoke) {
            "Сохранено · ждёт контроллер"
        } else {
            "Сохранено · восстановится при подключении"
        };
        v.text(274., 636., 12., status, MUTE);
        v.glass(639., 434., 376., 219.);
        v.text(663., 467., 19., "Проверка отдачи", WHITE);
        v.text(
            663.,
            504.,
            14.,
            "Обычная вибрация длится 0,35 секунды.",
            MUTE,
        );
        v.text(663., 531., 14., "HD-тест проходит слева направо.", MUTE);
        let running=self.hd_test_active();
        let test_idle=!running&&!self.operation_busy()&&!self.adv.running()&&!self.audio_busy;
        let can_test=can&&test_idle;
        if running{
            v.raw_text(663.,554.,13.,self.hd_test_progress(),GREEN);
        }else{
            v.text(663.,554.,13.,if !bt&&self.usb_audio_test_available(){
                "Через 4-канальный выход DualSense"
            }else if !bt&&self.status["speaker"]==true{
                "Нужен один USB/vDS-контроллер"
            }else if bt&&!xb{
                "Доступен по прямому Bluetooth"
            }else{"Для HD-теста нужен прямой Bluetooth"},SOFT);
        }
        if v.btn(663., 589., 157., "Вибрация", false, can_test) {
            self.send(json!({"op":"buzz"}))
        }
        if v.btn(
            831.,
            589.,
            159.,
            "HD-тест",
            false,
            test_idle && !xb && (if bt {can} else {self.usb_audio_test_available()}),
        ) {
            if !bt {
                self.audio(false);
                return;
            }
            self.send(json!({"op":"hd"}))
        }
    }
    fn effects(&mut self, v: &View, can: bool) {
        for (i, t) in [
            "Мой профиль",
            "Гонки",
            "Стрельба",
            "Пульсация",
            "Без эффектов",
        ]
        .iter()
        .enumerate()
        {
            if v.btn(
                250. + i as f32 * 154.,
                104.,
                146.,
                t,
                self.preset == i,
                true,
            ) {
                self.preset = i;
                self.fx = [
                    self.custom,
                    [[1, 1, 6, 18], [1, 3, 3, 18]],
                    [[1, 2, 2, 22], [2, 4, 6, 22]],
                    [[3, 3, 3, 22]; 2],
                    [[0, 2, 2, 22]; 2],
                ][i]
            }
        }
        for i in 0..2 {
            let x = 250. + i as f32 * 390.;
            v.glass(x, 164., 375., 384.);
            v.text(
                x + 22.,
                199.,
                19.,
                if i == 0 {
                    "L2   Левый курок"
                } else {
                    "R2   Правый курок"
                },
                WHITE,
            );
            let f = &mut self.fx[i];
            f[0] = f[0].min(3);
            for (j, t) in ["Выкл.", "Сопротивление", "Спуск", "Вибрация"]
                .iter()
                .enumerate()
            {
                if v.btn(
                    x + 22. + (j % 2) as f32 * 169.,
                    229. + (j / 2) as f32 * 47.,
                    162.,
                    t,
                    f[0] == j as u8,
                    true,
                ) {
                    f[0] = j as u8
                }
            }
            if f[0] > 0 {
                let (min, max) = if f[0] == 2 { (2, 7) } else { (0, 9) };
                v.slider(x + 25., 350., 325., "Начало хода", &mut f[1], min, max);
                v.slider(x + 25., 413., 325., "Сила", &mut f[2], 1, 8);
                if f[0] == 3 {
                    v.slider(x + 25., 476., 325., "Частота, Гц", &mut f[3], 1, 80)
                }
            } else {
                v.text(x + 22., 360., 15., "Сопротивление отключено", MUTE)
            }
        }
        v.text(
            250.,
            575.,
            14.,
            "Для штатных эффектов игры сбрось ручное сопротивление.",
            MUTE,
        );
        if v.btn(250., 610., 164., "Сбросить", false, can) {
            self.send(json!({"op":"reset"}))
        }
        if v.btn(620., 610., 200., "Сохранить профиль", false, true) {
            self.save()
        }
        if v.btn(834., 610., 181., "Применить", true, can) {
            self.send(json!({"op":"fx","left":self.fx[0],"right":self.fx[1]}))
        }
    }
    fn connect(&mut self,v:&View,emulated:bool,online:bool){
        let free=!self.operation_busy()&&!self.audio_busy&&!self.adv.running();
        v.glass(250.,100.,765.,141.);
        v.text(274.,128.,19.,"Физические геймпады",WHITE);
        let roster:Vec<(String,String)>=self.physical_devices().iter().filter_map(|d|{
            let id=d["id"].as_str()?.to_owned();let mut name=d["label"].as_str().unwrap_or("DualSense").to_owned();
            name.push_str(if d["virtual_usb"]==true{" · vDS USB"}else if d["bt"]==true{" · Bluetooth"}else{" · USB"});
            Some((id,name))
        }).collect();
        let mut selected=self.physical_selected().unwrap_or("").to_owned();
        let preview_physical=self.advanced_smoke&&self.shot==6&&std::env::args().any(|a|a=="--smoke-dropdown-physical");
        if v.dropdown_row("physical-controller",274.,157.,490.,"Активное устройство",&roster,&mut selected,free,preview_physical){self.select_physical(&selected);}
        v.end(990.,129.,13.,format!("Найдено: {}",roster.len()),MUTE);
        if v.btn(787.,170.,203.,"Переподключить HID",false,free&&!emulated){self.send(json!({"op":"rescan","usb":self.active()}));}
        v.glass(250.,255.,765.,204.);
        v.text(274.,285.,19.,"Виртуальный USB · vDS",WHITE);
        let a=self.selected();let inst=self.status["installed"]==true;let ready=self.status["ready"]==true;
        let registered=a["registered"]==true||a["connected"]==true;
        let active=self.status["virtualUsb"]==true;
        v.end(990.,285.,13.,if active{"Подключён"}else if ready{"Готов"}else if inst{"Нет готовности"}else{"Не установлен"},if ready||active{GREEN}else{MUTE});
        let line=if !inst{"Нужны vDS и USB/IP, чтобы игра видела настоящий DualSense."}else if active{"Виртуальный DualSense доступен; нативные эффекты остаются у игры."}else{"Подключай виртуальный USB только к выбранному Bluetooth-геймпаду."};
        v.text(274.,318.,14.,line,MUTE);
        let mut bridge_sel=self.sel.clone();
        let preview_vds=self.advanced_smoke&&self.shot==6&&std::env::args().any(|a|a=="--smoke-dropdown-vds");
        let items:Vec<(String,String)>=self.devices().iter().filter_map(|d|Some((d["address"].as_str()?.to_owned(),d["name"].as_str().unwrap_or("DualSense").to_owned()))).collect();
        if v.dropdown_row("vds-pairing",274.,343.,430.,"Сопряжение vDS",&items,&mut bridge_sel,free&&!emulated,preview_vds){self.sel=bridge_sel;}
        if v.btn(720.,356.,123.,"Обновить",false,free){self.refresh("list","")}
        if !inst {
            if v.btn(852.,356.,138.,"Скачать vDS",true,!self.smoke){v.ui.ctx().open_url(OpenUrl::new_tab(bridge::RELEASE));}
        }else{
            let enabled=free&&!emulated&&if registered{usb_detach_target(&self.status,&a)}else{!self.attached()&&(ready||self.status["admin"]==true)&&a["address"].as_str().is_some_and(bridge::address)};
            if v.btn(852.,356.,138.,if registered{"Отключить USB"}else{"Присоединить"},true,enabled){self.change(if registered{"detach"}else{"attach"});}
        }
        if v.btn(274.,407.,170.,"Звук Windows",false,!self.smoke){
            let _=std::process::Command::new(r"C:\Windows\explorer.exe").arg("ms-settings:sound").spawn();
        }
        if v.btn(454.,407.,187.,"Тест динамика",false,free&&!self.hd_test_active()&&self.usb_audio_test_available()){self.audio(true);}
        v.glass(250.,473.,765.,180.);
        v.text(274.,500.,19.,"Режим контроллера",WHITE);
        let selected_mode=self.emulation().to_owned();
        v.end(990.,500.,13.,if self.status["bus"]==true{"ViGEmBus готов"}else{"ViGEmBus недоступен"},MUTE);
        let allowed=self.emulation_allowed();
        for(i,(mode,title))in[("none","DualSense"),("xbox","Xbox 360"),("ds4","DualShock 4")].into_iter().enumerate(){
            let enabled=free&&(mode=="none"||mode==selected_mode||(!emulated&&allowed));
            if v.btn(274.+i as f32*241.,516.,233.,title,mode==selected_mode,enabled)&&mode!=selected_mode{
                self.request_emulation(mode);
            }
        }
        let old=self.dead;
        v.range(274.,577.,310.,"Мёртвая зона",&mut self.dead,0,45,true,|n|format!("{n}"));
        if self.dead!=old{self.send(json!({"op":"dead","dead":self.dead}));}
        v.text(612.,581.,13.,if self.emulation_gate.active()||matches!(&self.gate.queued,Some(ConnectionAction::Emulation{..})){"Переключение режима…"}else if !online{"Подключи геймпад."}else if emulated{"Перед сменой вернись в DualSense."}else if allowed{"Можно включить виртуальный геймпад."}else{"Проверь драйвер и владельца vDS."},MUTE);
        v.text(274.,634.,12.,"HidHide не меняется автоматически: игре могут быть видны оба устройства.",MUTE);
    }
    fn diagnostics(&mut self, v: &View) {
        v.glass(250., 100., 375., 450.);
        v.text(274., 137., 19., "Устройства и службы", WHITE);
        for (i, (name, on)) in [
            ("Ввод HID", self.frame["online"] == true),
            (
                "Служба vDS",
                self.status["svc"] == 4 || self.status["ready"] == true,
            ),
            ("Драйвер USB/IP", self.status["usbip"] == true),
            ("HidHide", self.status["hidhide"] == true),
            ("USB-геймпад", self.status["usb"] == true),
            ("Выход DualSense", self.status["speaker"] == true),
            ("Микрофон DualSense", self.status["mic"] == true),
            ("ViGEmBus", self.status["bus"] == true),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 185. + i as f32 * 44.;
            v.text(274., y, 15., name, WHITE);
            v.dot(585., y, 5., if on { GREEN } else { C::from_gray(99) });
            v.end(567., y, 13., if on { "Есть" } else { "Нет" }, MUTE);
        }
        v.glass(641., 100., 374., 450.);
        v.text(666., 137., 19., "Датчики", WHITE);
        if v.btn(824.,117.,167.,"Связь и частота",false,true){self.adv.diag_tab=1;}
        let s = &self.frame["state"];
        for (i, (t, key)) in [
            ("Гироскоп", "gyro"),
            ("Ускорение", "accel"),
            ("Стики", "axes"),
            ("Байты кнопок", "keys"),
        ]
        .iter()
        .enumerate()
        {
            let y = 184. + i as f32 * 57.;
            v.text(666., y, 14., t, MUTE);
            v.text(
                666.,
                y + 24.,
                16.,
                if i < 2 {
                    let values = &self.frame["motion_readout"][*key];
                    if values.is_array() {
                        format!("{} / {} / {} {}", motion_number(&values[0], i == 0),
                            motion_number(&values[1], i == 0), motion_number(&values[2], i == 0),
                            if i == 0 { "\u{00b0}/s" } else { "g" })
                    } else { "-".into() }
                } else if s[*key].is_array() {
                    s[*key].to_string()
                } else {
                    "-".into()
                },
                WHITE,
            );
        }
        v.text(666., 414., 14., "Тачпад", MUTE);
        v.boxy(666., 439., 324., 86., 11., C::from_black_alpha(85));
        v.stroke(666., 439., 324., 86., 11., tint(25));
        let touch_p = v.p().with_clip_rect(v.rect(666., 439., 324., 86.));
        let centers = crate::pad::touch_markers(v.p(), s).map(|marker| marker.map(|marker| {
            v.xy(674. + marker.u * 308., 447. + marker.v * 70.)
        }));
        crate::pad::draw_touch_markers(&touch_p, centers, 5.5 * v.k);
        let msg = self.status["problem"]
            .as_str()
            .or_else(|| self.frame["error"].as_str())
            .unwrap_or("Аудиоустройства определяются по имени в Windows.");
        // Localize before clipping; measuring the Russian original can truncate
        // a different English label halfway through its second word.
        let localized = crate::i18n::tr(msg);
        v.raw_text(252., 578., 14., v.fit_raw(750.,14., localized.as_ref()), MUTE);
        if v.btn(250., 610., 216., "Переподключить HID", false, !self.operation_busy()) {
            self.send(json!({"op":"rescan","usb":self.active()}))
        }
        if v.btn(799., 610., 216., "Обновить статус", true, !self.operation_busy()) {
            self.refresh("list", "")
        }
    }
}
impl App {
    fn motion(&mut self, v: &View, online: bool) {
        v.glass(250., 100., 765., 441.);
        v.text(
            275.,
            132.,
            16.,
            if online {
                "Поворачивай геймпад"
            } else {
                "Включи DualSense"
            },
            WHITE,
        );
        v.end(988., 132., 14., "3D: AHarmlessPotato · CC BY 4.0", MUTE);
        let pose = crate::motion::Pose(
            serde_json::from_value(self.frame["pose"].clone()).unwrap_or([1., 0., 0., 0.]),
        );
        for r in [100., 150., 200.] {
            v.p().add(Shape::ellipse_stroke(
                v.xy(632., 331.),
                vec2(r * 1.42, r * 0.68) * v.k,
                Stroke::new(v.k, tint(23)),
            ));
        }
        pose.draw(v.p(), v.xy(632., 321.), v.k * 0.92, &mut self.model);
        v.text(
            275.,
            513.,
            14.,
            "Держи геймпад ровно и нажми «В центр», чтобы задать исходное положение.",
            MUTE,
        );
        for (i, key) in ["gyro", "accel"].iter().enumerate() {
            let x = 252. + i as f32 * 298.;
            v.text(
                x,
                580.,
                14.,
                if i == 0 {
                    "Гироскоп, °/с"
                } else {
                    "Ускорение, g"
                },
                MUTE,
            );
            for (j, l) in ["X", "Y", "Z"].iter().enumerate() {
                let z = x + j as f32 * 94.;
                v.text(z, 616., 14., l, SOFT);
                let val = motion_number(&self.frame["motion_readout"][*key][j], *key == "gyro");
                v.text(z + 18., 616., 16., val, WHITE);
            }
        }
        if v.btn(854., 583., 161., "В центр", true, online) {
            self.send(json!({"op":"center"}))
        }
    }
}

fn motion_number(value: &Value, gyro: bool) -> String {
    let Some(n) = value.as_f64().filter(|n| n.is_finite()) else { return "-".into() };
    let places = if gyro { 0 } else { 2 };
    let n = if n.abs() < (if gyro { 0.5 } else { 0.005 }) { 0.0 } else { n };
    format!("{n:.places$}")
}

#[cfg(test)]
mod motion_readout_format_tests {
    use super::*;
    #[test]
    fn readout_is_in_physical_units_without_negative_zero() {
        assert_eq!(motion_number(&json!(-0.001), true), "0");
        assert_eq!(motion_number(&json!(-0.001), false), "0.00");
        assert_eq!(motion_number(&json!(90.0), true), "90");
        assert_eq!(motion_number(&json!(0.993), false), "0.99");
        assert_eq!(motion_number(&Value::Null, true), "-");
    }
}
#[cfg(test)]
mod stick_readout_format_tests {
    use super::*;
    #[test]
    fn home_uses_display_values_instead_of_drifting_raw_axes() {
        let frame=json!({"online":true,"state":{"axes":[132,124,255,0]},"stick_readout":[0,0,127,-128]});
        assert_eq!((0..4).map(|i|stick_number(&frame,i)).collect::<Vec<_>>(), ["0","0","127","-128"]);
        let old=json!({"online":true,"state":{"axes":[128,127,255,0]}});
        assert_eq!(stick_number(&old,1),"-1");
        let offline=json!({"online":false,"stick_readout":[12,15,16,17]});
        assert_eq!(stick_number(&offline,0),"-");
        assert_eq!(stick_number(&Value::Null,2),"-");
        assert_eq!(stick_number(&frame,4),"-");
    }
}