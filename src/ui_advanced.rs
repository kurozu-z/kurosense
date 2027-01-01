
use super::*;

const SWATCHES:[[u8;3];8]=[[186,146,255],[118,162,255],[76,219,229],[125,232,169],[255,181,100],[253,119,163],[237,237,251],[0,0,0]];

impl View<'_> {
    pub(super) fn fit(&self,width:f32,size:f32,text:&str)->String{
        self.fit_raw(width,size,i18n::tr(text).as_ref())
    }
    pub(super) fn fit_raw(&self,width:f32,size:f32,text:&str)->String{
        let mut s=text.to_owned();
        if self.p().layout_no_wrap(s.clone(),self.font(size,false),WHITE).size().x<=width*self.k {return s;}
        while !s.is_empty() && self.p().layout_no_wrap(format!("{s}…"),self.font(size,false),WHITE).size().x>width*self.k{s.pop();}
        format!("{s}…")
    }
    pub(super) fn compact_toggle(&self,x:f32,y:f32,w:f32,label:&str,on:&mut bool,enabled:bool)->bool{
        let response=if enabled{Some(self.hit(x,y-14.,w,28.))}else{None};
        let clicked=response.as_ref().is_some_and(|r|r.clicked());
        if clicked{*on=!*on;}
        self.text(x,y,14.,label,if enabled{WHITE}else{MUTE});
        self.boxy(x+w-40.,y-10.,40.,20.,10.,if *on{SOFT}else{tint(29)});
        self.dot(x+w-if *on{10.}else{30.},y,7.,if *on{INK}else{MUTE});
        clicked
    }
    pub(super) fn range(&self,x:f32,y:f32,w:f32,label:&str,value:&mut u8,min:u8,max:u8,enabled:bool,display:impl Fn(u8)->String)->bool{
        let old=*value;
        *value=(*value).clamp(min,max);
        if enabled{
            let r=self.ui.interact(self.rect(x-6.,y+10.,w+12.,30.),Id::new(("adv_range",x as i32,y as i32)),Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
            if let Some(p)=r.interact_pointer_pos(){*value=min+(((p.x-self.xy(x,y).x)/(w*self.k)).clamp(0.,1.)*(max-min) as f32).round() as u8;}
        }
        self.text(x,y,14.,label,MUTE);
        self.end(x+w,y,14.,display(*value),if enabled{WHITE}else{MUTE});
        let z=(*value-min) as f32/(max-min).max(1) as f32;
        self.bar(x,y+23.,w,z,if enabled{SOFT}else{tint(45)});
        self.dot(x+w*z,y+26.,6.5,if enabled{WHITE}else{MUTE});
        old!=*value
    }
    // A single menu implementation for all choices. Each caller supplies its own
    // stable key and item IDs; labels are display data and never drive selection.
    pub(super) fn dropdown_row(&self,key:&str,x:f32,y:f32,w:f32,label:&str,
        items:&[(String,String)],selected:&mut String,enabled:bool,fixture_open:bool)->bool
    {
        self.text(x,y,13.,label,MUTE);
        self.choice_dropdown(key,x,y+13.,w,label,items,selected,enabled,fixture_open,"Нет доступных устройств")
    }
    pub(super) fn close_dropdown(&self,key:&str){
        Popup::close_id(self.ui.ctx(),Id::new(("kurosense-dropdown",key)).with("popup"));
    }
    pub(super) fn choice_dropdown(&self,key:&str,x:f32,top:f32,w:f32,label:&str,
        items:&[(String,String)],selected:&mut String,enabled:bool,fixture_open:bool,empty_label:&str)->bool
    {
        let idx=items.iter().position(|(id,_)|id.as_str()==selected.as_str());
        let current=idx.map(|i|choice_label(items,i)).unwrap_or_else(||{
            i18n::tr(if !selected.is_empty(){"Выбранное устройство недоступно"}
            else if items.is_empty(){empty_label}
            else{"Выбрать устройство"}).into_owned()
        });
        let enabled=enabled&&!items.is_empty();
        let response=self.ui.interact(self.rect(x,top,w,40.),Id::new(("kurosense-dropdown",key)),
            if enabled{Sense::click()}else{Sense::hover()});
        let response=if enabled{response.on_hover_cursor(CursorIcon::PointingHand)}else{response};
        let popup_id=Popup::default_response_id(&response);
        if !enabled{Popup::close_id(self.ui.ctx(),popup_id);}
        else if fixture_open&&!Popup::is_id_open(self.ui.ctx(),popup_id){Popup::open_id(self.ui.ctx(),popup_id);}
        let open=enabled&&(Popup::is_id_open(self.ui.ctx(),popup_id)||response.clicked());
        let hot=enabled&&(response.hovered()||response.has_focus());
        self.boxy(x,top,w,40.,8.,if open||hot{tint(20)}else{tint(11)});
        self.stroke(x,top,w,40.,8.,if open||hot{SOFT.gamma_multiply(0.65)}else{tint(27)});
        let shorten=self.fit_raw(w-59.,14.,&current);
        self.raw_text(x+13.,top+20.,14.,shorten.clone(),if idx.is_some()&&enabled{WHITE}else{MUTE});
        // Crisp chevron, not two previous/next arrow buttons.
        let cy=top+20.;
        let cx=x+w-21.;
        let c=if enabled{if open||hot{SOFT}else{WHITE}}else{MUTE.gamma_multiply(0.65)};
        let dy=if open{-2.5}else{2.5};
        self.line(cx-5.,cy-dy,cx,cy+dy,1.5,c);
        self.line(cx,cy+dy,cx+5.,cy-dy,1.5,c);
        response.widget_info(||{
            let mut info=WidgetInfo::labeled(WidgetType::ComboBox,enabled,i18n::tr(label));
            info.current_text_value=Some(current.clone());
            info
        });
        if !open&&shorten!=current{response.clone().on_hover_text(&current);}
        if !enabled{return false;}
        let mut picked:Option<String>=None;
        let k=self.k;
        let menu_width=(w-14.)*k;
        let frame=egui::Frame::NONE
            .fill(C::from_rgb(32,37,47))
            .stroke(Stroke::new(k,C::from_rgb(65,77,94)))
            .corner_radius(10.*k)
            .inner_margin(Margin::same((6.*k).round() as i8));
        Popup::menu(&response)
            .id(popup_id)
            .gap(5.*k)
            .width(w*k)
            .frame(frame)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui|{
                ui.set_min_width(menu_width);
                ui.set_max_width(menu_width);
                ui.spacing_mut().item_spacing.y=3.*k;
                ui.label(RichText::new(format!("{}  ·  {}",i18n::tr(label),items.len())).color(MUTE).font(self.font(12.,false)));
                egui::ScrollArea::vertical()
                    .id_salt(("choice-items",key))
                    .max_height(228.*k)
                    .auto_shrink([false,true])
                    .show(ui,|ui|{
                        let row_width=ui.available_width().min(menu_width-10.*k);
                        for (i,(id,_)) in items.iter().enumerate(){
                            let name=choice_label(items,i);
                            let is_selected=id.as_str()==selected.as_str();
                            let (rect,r)=ui.allocate_exact_size(vec2(row_width,37.*k),Sense::click());
                            let r=r.on_hover_cursor(CursorIcon::PointingHand);
                            r.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,is_selected,&name));
                            let fill=if is_selected{C::from_rgba_unmultiplied(112,168,255,40)}
                                else if r.hovered()||r.has_focus(){tint(19)}else{C::TRANSPARENT};
                            ui.painter().rect_filled(rect,6.*k,fill);
                            let visible=self.fit_raw(row_width/k-39.,13.,&name);
                            ui.painter().text(rect.left_center()+vec2(10.*k,0.),Align2::LEFT_CENTER,
                                &visible,self.font(13.,false),if is_selected{SOFT}else{WHITE});
                            if is_selected{
                                let p=rect.right_center()-vec2(13.*k,0.);
                                ui.painter().line_segment([p+vec2(-5.*k,0.),p+vec2(-1.*k,4.*k)],Stroke::new(1.7*k,SOFT));
                                ui.painter().line_segment([p+vec2(-1.*k,4.*k),p+vec2(6.*k,-4.*k)],Stroke::new(1.7*k,SOFT));
                                if response.clicked(){r.scroll_to_me(Some(Align::Center));}
                            }
                            if r.clicked(){picked=Some(id.clone());ui.close();}
                            if visible!=name{r.on_hover_text(&name);}
                        }
                    });
            });
        if let Some(id)=picked{
            if id!=*selected{*selected=id;return true;}
        }
        false
    }
    pub(super) fn chips(&self,x:f32,y:f32,w:f32,color:&mut [u8;3],enabled:bool)->bool{
        let mut changed=false;
        for (i,rgb) in SWATCHES.into_iter().enumerate(){
            let cx=x+17.+i as f32*(w-34.)/7.;
            if enabled&&self.hit(cx-16.,y-16.,32.,32.).on_hover_text(format!("#{:02X}{:02X}{:02X}",rgb[0],rgb[1],rgb[2])).clicked(){*color=rgb;changed=true;}
            if *color==rgb{self.p().circle_stroke(self.xy(cx,y),14.2*self.k,Stroke::new(1.5*self.k,WHITE));}
            self.dot(cx,y,10.4,C::from_rgb(rgb[0],rgb[1],rgb[2]));
            if i==7{self.line(cx-5.,y+5.,cx+5.,y-5.,1.4,MUTE);}
        }
        changed
    }
    pub(super) fn segment(&self,x:f32,y:f32,w:f32,labels:&[&str],idx:&mut usize,enabled:bool)->bool{
        let gap=6.;let bw=(w-gap*(labels.len()-1) as f32)/labels.len() as f32;let mut changed=false;
        for(i,label)in labels.iter().enumerate(){if self.btn(x+i as f32*(bw+gap),y,bw,label,i==*idx,enabled){changed|=*idx!=i;*idx=i;}}
        changed
    }
    pub(super) fn optional_gain(&self,x:f32,y:f32,w:f32,label:&str,value:&mut Option<u8>,default:u8)->bool{
        let old=*value;let mut on=value.is_some();
        if self.compact_toggle(x,y,w,label,&mut on,true){*value=on.then_some(default);}
        let mut a=value.unwrap_or(default);
        self.range(x,y+32.,w,"Уровень",&mut a,0,100,on,|v|format!("{v}%"));
        if on{*value=Some(a);}
        old!=*value
    }
}
fn list_items(value:&Value)->Vec<(String,String)> {
    let mut seen=std::collections::BTreeSet::new();
    value.as_array().into_iter().flatten().filter_map(|v|{
        let id=v["id"].as_str()?.to_owned();
        let name=v["name"].as_str()?.trim().to_owned();
        (!id.is_empty()&&!name.is_empty()&&seen.insert(id.clone())).then_some((id,name))
    }).collect()
}
fn choice_label(items:&[(String,String)],index:usize)->String{
    let(id,name)=&items[index];
    if items.iter().enumerate().any(|(i,(_,other))|i!=index&&other==name){
        let suffix=|id:&str|id.chars().rev().take(7).collect::<Vec<_>>().into_iter().rev().collect::<String>();
        let short=suffix(id);
        // Identical tail identifiers (e.g. same executable basename) must still
        // be distinguishable, so show the full ID/path in that case.
        let identity=if items.iter().enumerate().any(|(i,(other_id,other))|
            i!=index&&other==name&&suffix(other_id)==short){id.as_str()}else{short.as_str()};
        format!("{name} · {identity}")
    }else{name.clone()}
}
#[cfg(test)]
mod endpoint_tests{
    use super::*;
    #[test]
    fn dropdown_entries_keep_distinct_endpoint_ids_and_disambiguate_names(){
        let items=list_items(&json!([
            {"id":"endpoint-00001","name":"Speaker"},{"id":"endpoint-00002","name":"Speaker"},
            {"id":"endpoint-00001","name":"Duplicate"},{"id":"","name":"Invalid"},{"id":"other","name":"Other"}]));
        assert_eq!(items.len(),3);
        assert_eq!(items[0].0,"endpoint-00001");
        assert_ne!(choice_label(&items,0),choice_label(&items,1));
        assert_eq!(choice_label(&items,2),"Other");
        let paths=vec![
            (r"C:\Games\A\game.exe".into(),"game.exe".into()),
            (r"D:\Other\game.exe".into(),"game.exe".into())];
        assert_ne!(choice_label(&paths,0),choice_label(&paths,1));
        assert!(choice_label(&paths,0).contains(r"C:\Games\A\game.exe"));
    }
}
impl App {
    pub(super) fn audio_page(&mut self,v:&View,can:bool,bt:bool,emulated:bool){
        v.segment(250.,100.,765.,&["Audio-to-Haptics","Отдача контроллера"],&mut self.adv.audio_tab,true);
        if self.adv.audio_tab==1{
            self.feedback_page(v,can,bt,emulated);
            return;
        }
        let mut st=self.adv.audio_status.clone();
        // Optional dropdown captures reuse the existing isolated advanced UI fixture.
        // These mock endpoints never reach the worker or persistent preferences.
        let preview_source=self.advanced_smoke&&self.shot==0&&std::env::args().any(|a|a=="--smoke-dropdown-source");
        let preview_target=self.advanced_smoke&&self.shot==0&&std::env::args().any(|a|a=="--smoke-dropdown-target");
        if preview_source||preview_target{
            let source_names=["Динамики (Sound BlasterX G1)","Наушники (USB Audio Device)","Динамики — очень длинное имя устройства вывода Windows для проверки полного названия",
                "Цифровой звук HDMI","Монитор NVIDIA High Definition Audio","Гарнитура Bluetooth Stereo","Виртуальный кабель A",
                "Виртуальный кабель B","Устройство вывода Windows","HDMI 2","Динамики ноутбука","Тестовый аудиовыход"];
            let target_names=["DualSense — тестовый 4-канальный USB","DualSense Edge — тестовый USB/vDS",
                "DualSense — очень длинное тестовое название четырёхканального аудиовыхода Windows для проверки"];
            st["sources"]=json!(source_names.into_iter().enumerate().map(|(i,name)|json!({"id":format!("mock-source-{i}"),"name":i18n::tr(name).into_owned()})).collect::<Vec<_>>());
            st["targets"]=json!(target_names.into_iter().enumerate().map(|(i,name)|json!({"id":format!("mock-target-{i}"),"name":i18n::tr(name).into_owned()})).collect::<Vec<_>>());
            self.adv.haptic.source="mock-source-0".into();
            self.adv.haptic.target="mock-target-1".into();
        }
        let running=st["running"]==true;
        let pending=self.adv.audio_pending||st["starting"]==true||st["listing"]==true;
        let free=!self.operation_busy()&&!self.audio_busy&&!pending;
        v.glass(250.,155.,375.,292.);
        v.text(274.,181.,19.,"Источник и устройство",WHITE);
        let sources=list_items(&st["sources"]);let targets=list_items(&st["targets"]);
        let mut mode=if self.adv.haptic.mode=="rumble"{1}else{0};
        if v.segment(274.,197.,327.,&["HD · USB/vDS","Моторы · USB/BT"],&mut mode,!running&&!pending){self.adv.haptic.mode=if mode==1{"rumble".into()}else{"hd".into()};}
        v.dropdown_row("audio-source",274.,252.,327.,"Звук Windows (loopback)",&sources,&mut self.adv.haptic.source,!running&&free,preview_source);
        if mode==0{
            v.dropdown_row("audio-target",274.,314.,327.,"4-канальный выход DualSense",&targets,&mut self.adv.haptic.target,!running&&free,preview_target);
        }else{
            // Switching to normal motors closes the unused HD endpoint menu.
            v.close_dropdown("audio-target");
            v.text(274.,330.,14.,"Обычные моторы выбранного геймпада",WHITE);
            v.text(274.,352.,12.,"Этот режим — не HD-отдача.",MUTE);
        }
        let ready=!self.hd_test_active()&&self.adv.haptic.valid(&st)&&!emulated&&free&&if mode==1{can&&!self.selected_virtual_usb()}else{true};
        if v.btn(274.,375.,155.,"Обновить список",false,!pending&&!running){self.audio_command("audio-list")}
        if v.btn(440.,375.,161.,if running{"Остановить"}else{"Запустить"},true,if running{!pending}else{ready}){
            self.audio_command(if running{"audio-stop"}else{"audio-start"});
        }
        let status=if self.hd_test_active(){"HD-тест выполняется"}else if pending{"Ожидание…"}else if let Some(err)=st["error"].as_str().filter(|x|!x.is_empty()){err}
            else if running{"Захват активен"}else if emulated{"Останови эмуляцию перед отдачей"}
            else if sources.is_empty(){"Обнови список источников звука"}
            else if mode==0&&targets.is_empty(){"Нужен доступный 4-канальный выход USB/vDS"}
            else if mode==1&&!can{"Подключи геймпад напрямую по USB/Bluetooth"}
            else if mode==1&&self.selected_virtual_usb(){"Для обычных моторов отключи виртуальный USB"}
            else if mode==1{"Выбери источник и нажми «Запустить»"}
            else{"Выбери оба устройства и нажми «Запустить»"};
        v.text(274.,430.,12.,v.fit(327.,12.,status),if running{GREEN}else{MUTE});
        v.glass(641.,155.,374.,292.);
        v.text(665.,187.,19.,"Сигнал",WHITE);
        v.end(991.,187.,13.,if running{"Активен"}else{"Выключен"},if running{GREEN}else{MUTE});
        v.range(665.,226.,326.,"Сила Audio-to-Haptics",&mut self.adv.haptic.gain,0,100,true,|n|format!("{n}%"));
        v.range(665.,282.,326.,"Доп. задержка",&mut self.adv.haptic.delay,0,120,true,|n|format!("{n} мс"));
        v.compact_toggle(665.,340.,326.,"Автоподстройка буфера",&mut self.adv.haptic.adaptive,true);
        v.text(665.,366.,12.,"Только программная буферизация, не измерение эфира.",MUTE);
        let buffer=st["buffer_ms"].as_f64().map(|n|format!("{n:.1} мс")).unwrap_or_else(||"—".into());
        if v.btn(665.,387.,153.,"Подобрать буфер",false,running&&st["adaptive"]==true&&!pending&&st["calibration"]!="sampling"){
            self.audio_command("audio-calibrate");
        }
        let calibration=match st["calibration"].as_str(){Some("sampling")=>"Измеряю пакеты…",Some("done")=>"Буфер подобран",Some("insufficient")=>"Нужно больше звука",_=>"Буферизация"};
        v.end(991.,399.,12.,calibration,MUTE);
        v.end(991.,422.,12.,format!("{buffer} · пропуски {}",st["drops"].as_u64().unwrap_or(0)),MUTE);
        v.glass(250.,464.,765.,189.);
        v.text(274.,494.,19.,"Эквалайзер отдачи",WHITE);
        for(i,name)in["НЧ","СЧ","ВЧ"].into_iter().enumerate(){
            let mut q=(self.adv.haptic.eq[i]+12) as u8;
            v.range(274.+i as f32*245.,530.,210.,name,&mut q,0,24,true,|u|format!("{:+} дБ",u as i8-12));
            self.adv.haptic.eq[i]=q as i8-12;
        }
        v.text(274.,628.,12.,"Эквалайзер меняет только тактильный сигнал, не музыку.",MUTE);
        if v.btn(785.,599.,205.,"Применить",false,running&&free){self.audio_command("audio-config")}
    }
    fn feedback_page(&mut self,v:&View,can:bool,bt:bool,emulated:bool){
        v.glass(250.,155.,375.,498.);
        v.text(274.,187.,19.,"Сила и громкость",WHITE);
        v.range(274.,225.,327.,"Обычная вибрация",&mut self.adv.feedback.rumble_gain,0,100,true,|n|format!("{n}%"));
        v.range(274.,281.,327.,"HD-отдача",&mut self.adv.feedback.hd_gain,0,100,true,|n|format!("{n}%"));
        v.line(274.,330.,601.,330.,1.,tint(25));
        v.optional_gain(274.,357.,327.,"Динамик · вручную",&mut self.adv.feedback.speaker,50);
        v.optional_gain(274.,447.,327.,"Наушники · вручную",&mut self.adv.feedback.headset,50);
        v.text(274.,548.,12.,"Громкость — усиление HW на USB/аудиопути.",MUTE);
        v.text(274.,571.,12.,if bt{"Обычный Bluetooth не гарантирует этот путь."}else{"Не меняет системную громкость Windows."},MUTE);
        v.text(274.,625.,13.,"Без ручного управления — приоритет игры.",MUTE);
        v.glass(641.,155.,374.,498.);
        v.text(665.,187.,19.,"Тачпад и тест",WHITE);
        v.optional_gain(665.,225.,326.,"Тактильное касание",&mut self.adv.feedback.touch_strength,35);
        v.text(665.,316.,13.,"Короткий импульс обычного мотора при касании.",MUTE);
        v.text(665.,339.,12.,"Не HD-эффект. Приоритет вибрации игры сохраняется.",MUTE);
        let testing=self.hd_test_active();
        let test_idle=!testing&&!self.operation_busy()&&!self.audio_busy&&!self.adv.running();
        let can_test=can&&test_idle;
        if v.btn(665.,377.,157.,"Вибрация",false,can_test){self.send(json!({"op":"buzz"}));}
        if v.btn(833.,377.,158.,"HD-тест",false,test_idle&&!emulated&&(if bt{can}else{self.usb_audio_test_available()})){
            if bt{self.send(json!({"op":"hd"}))}else{self.audio(false)}
        }
        if testing{
            v.raw_text(665.,445.,12.,self.hd_test_progress(),GREEN);
        }else if !bt&&self.status["speaker"]==true&&!self.usb_audio_test_available(){
            v.text(665.,445.,12.,"Нужен один USB/vDS-контроллер",MUTE);
        }
        let ok=can&&!testing&&!self.operation_busy()&&!self.adv.running();
        if v.btn(665.,475.,326.,"Применить отдачу",true,ok){self.apply_feedback(self.adv.feedback)}
        if v.btn(665.,524.,326.,"Вернуть управление игре",false,ok){
            self.adv.feedback=Feedback::default();
            self.apply_feedback(self.adv.feedback);
        }
        let feedback=if self.frame["feedback_error"].is_string(){"Сохранено · часть параметров недоступна"}
            else if self.frame["feedback_pending"]==true {"Ожидает подходящий маршрут"}
            else if self.adv.feedback==self.adv.feedback_applied{"Настройки запомнены"}else{"Изменения не применены"};
        v.text(665.,609.,13.,feedback,MUTE);
    }
    pub(super) fn lights_page(&mut self,v:&View,can:bool){
        v.glass(250.,100.,375.,498.);
        v.text(274.,133.,19.,"RGB-подсветка",WHITE);
        let mut own=self.adv.light_draft.rgb.is_some();
        if v.compact_toggle(274.,176.,327.,"Ручное управление RGB",&mut own,true){
            self.adv.light_draft.rgb=own.then_some(self.color);
        }
        let mut mode=self.adv.light_draft.rgb_mode as usize;
        if v.segment(274.,205.,327.,&["Цвет","Цикл","Заряд"],&mut mode,own){self.adv.light_draft.rgb_mode=mode as u8;}
        v.text(274.,269.,13.,if mode==1{"Начальный цвет"}else{"Выбранный цвет"},MUTE);
        v.chips(274.,299.,327.,&mut self.color,own&&mode!=2);
        if mode==1{
            v.text(274.,345.,13.,"Конечный цвет",MUTE);
            v.chips(274.,375.,327.,&mut self.adv.light_draft.rgb_end,own);
            let mut q=(self.adv.light_draft.period_ms/500) as u8;
            v.range(274.,429.,327.,"Полный цикл",&mut q,3,60,own,|u|format!("{:.1} с",u as f32*0.5));
            self.adv.light_draft.period_ms=q as u16*500;
        }else if mode==2{
            v.text(274.,362.,14.,"Красный → янтарный → зелёный",WHITE);
            v.text(274.,389.,12.,"Цвет меняется по уровню заряда.",MUTE);
            v.text(274.,412.,12.,"Без данных о батарее подсветка не меняется.",MUTE);
        }else{
            v.text(274.,361.,14.,"Один цвет без анимации",WHITE);
            v.text(274.,387.,12.,"Ручной цвет восстанавливается после подключения.",MUTE);
        }
        v.text(274.,553.,12.,"Режимы работают только после «Применить».",MUTE);
        v.glass(641.,100.,374.,498.);
        v.text(665.,133.,19.,"Индикаторы игрока",WHITE);
        let mut player=self.adv.light_draft.players.is_some();
        if v.compact_toggle(665.,176.,326.,"Ручное управление LED",&mut player,true){self.adv.light_draft.players=player.then_some(self.player_mask);}
        let mut pm=self.adv.light_draft.player_mode as usize;
        if v.segment(665.,205.,326.,&["Свои LED","По заряду"],&mut pm,player){self.adv.light_draft.player_mode=pm as u8;}
        if pm==0 {
            for i in 0..5{
                let x=665.+i as f32*66.;
                if player&&v.hit(x,270.,61.,49.).clicked(){self.player_mask^=1<<i;}
                let on=self.player_mask&(1<<i)!=0;
                v.boxy(x,270.,61.,49.,9.,if on{tint(35)}else{tint(12)});
                v.stroke(x,270.,61.,49.,9.,tint(26));
                v.boxy(x+27.,281.,7.,26.,3.,if on{WHITE}else{MUTE.gamma_multiply(0.45)});
            }
        }else{v.text(665.,284.,14.,"1–5 белых LED по заряду батареи",WHITE);v.text(665.,309.,12.,"Заряд неизвестен — управление не меняется.",MUTE);}
        v.line(665.,348.,991.,348.,1.,tint(25));
        v.text(665.,376.,18.,"Оранжевый LED",WHITE);
        let mut led=self.adv.feedback.mute_led.map_or(0,|n|n as usize+1);
        if v.segment(665.,402.,326.,&["Игра","Выкл.","Горит","Пульс"],&mut led,true){self.adv.feedback.mute_led=(led>0).then(||(led-1) as u8);}
        v.text(665.,462.,12.,"Только индикатор, не выключает микрофон.",MUTE);
        if v.btn(665.,492.,326.,"Применить LED микрофона",false,can&&!self.operation_busy()){
            self.apply_feedback(Feedback{mute_led:self.adv.feedback.mute_led,..self.adv.feedback_applied});
        }
        v.text(665.,557.,12.,"Игра получает приоритет после возврата управления.",MUTE);
        let active=self.lighting.manual();
        let msg=if active&&self.lighting!=self.draft_lighting(){"Изменения не применены"}else if active{"Ручной режим сохранён"}else{"Управление игры"};
        v.text(250.,632.,13.,msg,MUTE);
        if v.btn(595.,611.,202.,"Отдать игре",false,active&&!self.operation_busy()){self.release_lighting();}
        if v.btn(810.,611.,205.,"Применить подсветку",true,can&&!self.operation_busy()){self.apply_lighting();}
    }
    pub(super) fn telemetry_page(&mut self,v:&View){
        v.glass(250.,100.,765.,347.);
        v.text(274.,137.,19.,"Частота и стабильность отчётов",WHITE);
        if v.btn(825.,118.,165.,"Датчики",false,true){self.adv.diag_tab=0;}
        let t=&self.frame["telemetry"];
        let metric=|k:&str,unit:&str,places:usize|t[k].as_f64().filter(|x|x.is_finite()).map(|n|format!("{n:.places$} {unit}")).unwrap_or("—".into());
        for(i,(name,val))in [
            ("Частота",metric("hz","Гц",0)),("Средний интервал",metric("mean_ms","мс",2)),("Джиттер",metric("jitter_ms","мс",2)),
            ("P95 интервала",metric("p95_ms","мс",2)),("Последний пакет",metric("age_ms","мс",0)),("Разрывы",metric("gaps","",0)),
        ].into_iter().enumerate(){
            let x=274.+(i%3) as f32*247.;let y=194.+(i/3) as f32*93.;
            v.boxy(x,y,223.,78.,10.,tint(10));v.text(x+15.,y+21.,13.,name,MUTE);v.text(x+15.,y+51.,22.,val,WHITE);
        }
        v.text(274.,408.,13.,format!("Получено отсчётов: {}",t["samples"].as_u64().unwrap_or(0)),MUTE);
        v.glass(250.,464.,765.,189.);
        v.text(274.,496.,19.,"Качество Bluetooth",WHITE);
        let rssi=t["bt_signal"].as_f64().map(|n|format!("{n:.0} (Windows)")).unwrap_or("Недоступно".into());
        v.text(274.,531.,15.,format!("Сила сигнала: {rssi}"),MUTE);
        v.text(274.,561.,13.,"Интервалы измеряются в приложении, это не задержка от пальца до игры.",MUTE);
        v.text(274.,586.,13.,"Сигнал берётся у Windows, не вычисляется из пропусков. Единицы не гарантированы.",MUTE);
        if v.btn(808.,604.,182.,"Переподключить HID",false,!self.operation_busy()&&!self.adv.running()){self.send(json!({"op":"rescan","usb":self.active()}))}
    }
}
