
use super::*;
use crate::lifecycle::AutorunStatus;
impl View<'_>{
    fn edit(&mut self,x:f32,y:f32,w:f32,text:&mut String,hint:&str){
        let rect=self.rect(x,y,w,34.);
        let font=self.font(14.,false);
        self.ui.put(rect,TextEdit::singleline(text).hint_text(i18n::tr(hint).into_owned()).font(font).desired_width(rect.width()));
    }
}
impl App{
    pub(super) fn profiles_page(&mut self,v:&mut View){
        v.glass(250.,100.,375.,553.);
        v.text(274.,135.,19.,"Мои профили",WHITE);
        let active_name=self.rt.profiles.store.get(&self.rt.profiles.active).map(|p|display_profile_name(&p.id,&p.name)).unwrap_or("—".into());
        v.text(274.,165.,13.,v.fit(327.,13.,&format!("Активен: {}",active_name)),GREEN);
        let entries:Vec<(String,String)>=self.rt.profiles.store.profiles().iter().map(|p|(p.id.clone(),display_profile_name(&p.id,&p.name))).collect();
        let count=entries.len();let mut offset=self.rt.profiles.offset.min(count.saturating_sub(5));
        for (row,(id,name)) in entries.iter().skip(offset).take(5).enumerate(){
            let y=190.+row as f32*42.;
            let selected=id==&self.rt.profiles.selected;
            let r=v.hit(274.,y,327.,37.);
            v.boxy(274.,y,327.,37.,8.,if selected{C::from_rgba_unmultiplied(112,168,255,36)}else if r.hovered(){tint(19)}else{tint(8)});
            v.raw_text(286.,y+18.,14.,v.fit_raw(260.,14.,name),WHITE);
            if id==&self.rt.profiles.active{v.dot(588.,y+18.,4.,GREEN);}
            if r.clicked()&&!self.smoke{self.profile_select_editor(id.clone());}
        }
        v.text(274.,417.,12.,format!("{} профилей",count),MUTE);
        if v.btn(511.,396.,43.,"‹",false,offset>0){offset=offset.saturating_sub(5);}
        if v.btn(558.,396.,43.,"›",false,offset+5<count){offset+=5;}
        self.rt.profiles.offset=offset;
        v.text(274.,457.,13.,"Название профиля",MUTE);
        v.edit(274.,471.,327.,&mut self.rt.profiles.name,"Название");
        let write=self.rt.profiles.writable&&!self.smoke;
        let name=self.rt.profiles.name.trim().to_owned();
        let id=self.rt.profiles.selected.clone();
        if v.btn(274.,514.,104.,"Создать",false,write&&!name.is_empty()){
            let settings=self.profile_snapshot(json!({}));
            if let Some(new)=self.profile_edit(|s|s.create(&name,settings)){self.profile_select_editor(new);self.rt.profiles.offset=count.saturating_sub(4);}
        }
                if v.btn(386.,514.,104.,"Имя",false,write&&!name.is_empty()){
            let stored=if id=="default"&&name.as_str()==i18n::tr("По умолчанию").as_ref()&&self.rt.profiles.store.get("default").is_some_and(|p|p.name=="По умолчанию"){"По умолчанию".to_owned()}else{name.clone()};
            self.profile_edit(|s|s.rename(&id,&stored));
        }
        if v.btn(498.,514.,103.,if self.rt.profiles.delete_armed{"Точно?"}else{"Удалить"},false,write&&id!="default"){
            if self.rt.profiles.delete_armed{
                if self.profile_edit(|s|s.delete(&id)).is_some(){self.profile_select_editor("default".into());}
                self.rt.profiles.delete_armed=false;
            }else{self.rt.profiles.delete_armed=true;}
        }
        let safe=write&&!self.operation_busy()&&!self.adv.running();
        if v.btn(274.,564.,157.,"Сохранить",false,write){
            let old=self.rt.profiles.store.get(&id).map(|p|p.settings.clone()).unwrap_or_default();
            let value=self.profile_snapshot(old);self.profile_edit(|s|s.update(&id,value));
        }
        if v.btn(442.,564.,159.,"Выбрать",true,safe){self.profile_activate(&id);}
        v.text(274.,629.,12.,"Сохранение не запускает эффекты само по себе.",MUTE);
        v.glass(641.,100.,374.,553.);
        v.text(665.,135.,19.,"Правила профиля",WHITE);
        let mut auto=self.rt.profiles.store.auto_switch;
        if v.compact_toggle(665.,173.,326.,"Автопрофиль по игре",&mut auto,write){self.profile_edit(|s|{s.auto_switch=auto;Ok(())});}
        let source=self.rt.profiles.source.clone();
        v.text(665.,201.,12.,v.fit(326.,12.,&source),MUTE);
        v.compact_toggle(665.,234.,326.,"Применять ручные курки",&mut self.rt.profiles.manual_fx,write);
        v.text(665.,260.,12.,"Флаг действует после сохранения профиля.",MUTE);
        v.line(665.,283.,991.,283.,1.,tint(22));
        v.text(665.,303.,14.,"Путь к .exe игры",WHITE);
        v.edit(665.,319.,326.,&mut self.rt.profiles.game_path,r"C:\Games\game.exe");
        let path=self.rt.profiles.game_path.trim().trim_matches('"').to_string();
        if v.btn(665.,363.,159.,"Привязать игру",false,write&&!path.is_empty()){
            if self.profile_edit(|s|s.bind_game(&id,std::path::Path::new(&path))).is_some(){self.rt.profiles.game_path.clear();}
        }
        let mut games=self.rt.profiles.store.get(&id).map(|p|p.games.clone()).unwrap_or_default();
        let preview_games=self.advanced_smoke&&self.shot==4&&std::env::args().any(|a|a=="--smoke-dropdown-games");
        if preview_games{
            games=[r"C:\Games\A\game.exe",r"D:\Other\game.exe",r"C:\Games\Racing\Racing-Windows-Shipping.exe",
                r"D:\Games\Adventure\AdventureGame.exe",r"C:\Games\Action\Action.exe",
                r"C:\Games\Flight\FlightSimulator.exe",r"C:\Games\LongTitle\A-game-with-a-very-long-executable-display-name-testing-the-dropdown.exe",
                r"D:\Games\Demo\demo.exe"].into_iter().map(str::to_owned).collect();
        }
        let index=self.rt.profiles.game_offset.min(games.len().saturating_sub(1));
        if v.btn(834.,363.,157.,"Убрать привязку",false,write&&!games.is_empty()){
            if let Some(g)=games.get(index){self.profile_edit(|s|s.unbind_game(&id,g));}
        }
        let game_items=games.iter().map(|path|{
            let name=path.rsplit(['\\','/']).next().unwrap_or(path.as_str()).to_owned();
            (path.clone(),name)
        }).collect::<Vec<_>>();
        let mut game=games.get(index).cloned().unwrap_or_default();
        if v.choice_dropdown("bound-games",665.,409.,326.,"Привязанные игры",&game_items,&mut game,!games.is_empty(),preview_games,"Нет привязок"){
            if let Some(i)=games.iter().position(|p|p==&game){self.rt.profiles.game_offset=i;}
        }
        v.line(665.,454.,991.,454.,1.,tint(22));
        v.text(665.,477.,18.,"Для контроллера",WHITE);
        let stable=self.selected_stable_id();
        let bound=stable.as_deref().and_then(|d|self.rt.profiles.store.device_profile(d)).and_then(|p|self.rt.profiles.store.get(p)).map(|p|display_profile_name(&p.id,&p.name));
        v.text(665.,508.,13.,if let Some(b)=&bound{format!("Назначен: {b}")}else if stable.is_some(){"Устройство определено · профиль не назначен".into()}else{"Нужен постоянный ID реального геймпада".into()},MUTE);
        if v.btn(665.,531.,158.,"Назначить",false,write&&stable.is_some()){
            if let Some(d)=stable.as_deref(){self.profile_edit(|s|s.associate_device(d,Some(&id)));}
        }
        if v.btn(833.,531.,158.,"Снять",false,write&&bound.is_some()){
            if let Some(d)=stable.as_deref(){self.profile_edit(|s|s.associate_device(d,None));}
        }
        let msg=if self.rt.profiles.issue.is_empty(){"Только выбранный профиль · без автоэмуляции и захвата."}else{self.rt.profiles.issue.as_str()};
        v.text(665.,629.,12.,v.fit(326.,12.,msg),MUTE);
    }
    pub(super) fn settings_page(&mut self,v:&mut View){
        v.glass(250.,100.,375.,553.);
        v.text(274.,132.,19.,"Windows и питание",WHITE);
        v.text(274.,168.,13.,"Язык интерфейса",MUTE);
        let mut lang=self.language.index();
        if v.segment(425.,148.,176.,&["English","Русский"],&mut lang,true){self.change_language(Language::from_index(lang));}
        v.compact_toggle(274.,210.,327.,"Сворачивать в трей",&mut self.rt.prefs_draft.minimize_to_tray,true);
        v.compact_toggle(274.,248.,327.,"Закрывать в трей",&mut self.rt.prefs_draft.close_to_tray,true);
        v.compact_toggle(274.,286.,327.,"Автозапуск в трее",&mut self.rt.prefs_draft.start_hidden,true);
        let ar=self.rt.autorun;
        let enabled=matches!(ar,Some(AutorunStatus::Enabled{..}));
        let controllable=matches!(ar,Some(AutorunStatus::Disabled|AutorunStatus::Enabled{..}));
        v.text(274.,322.,14.,if enabled{"Автозапуск включён"}else if controllable{"Автозапуск выключен"}else{"Статус автозапуска недоступен"},MUTE);
        if v.btn(274.,340.,327.,if enabled{"Отключить автозапуск"}else{"Включить автозапуск"},false,controllable&&!self.smoke){self.set_autorun(!enabled);}
        v.line(274.,394.,601.,394.,1.,tint(22));
        v.text(274.,419.,19.,"Автоотключение",WHITE);
        v.compact_toggle(274.,451.,327.,"Отключать при простое",&mut self.rt.idle_enabled,true);
        v.range(274.,487.,327.,"Через",&mut self.rt.idle_draft,1,120,self.rt.idle_enabled,|x|format!("{x} мин"));
        let idle=self.frame["telemetry"]["idle_seconds"].as_u64().map(|s|format!("Простой: {} с",s)).unwrap_or("Простой: —".into());
        v.text(274.,550.,13.,if self.frame["telemetry"]["idle_supported"]==true{idle.as_str()}else{"Только прямой Bluetooth · сейчас недоступно"},MUTE);
        v.text(274.,573.,12.,"vDS, эмуляция и аудио не отключаются по таймеру.",MUTE);
        if v.btn(274.,600.,327.,"Применить настройки",true,!self.smoke){self.apply_lifecycle();}
        v.glass(641.,100.,374.,553.);
        v.text(665.,135.,19.,"Голосовые команды",WHITE);
        if v.compact_toggle(665.,177.,326.,"Разрешить локальный голос",&mut self.rt.voice_opt_in,true){
            if !self.rt.voice_opt_in{self.rt.voice=None;self.rt.voice_held=false;}
            if let Err(e)=self.persist_profile(){self.note(e);}
        }
        if v.segment(665.,205.,326.,&["English","Русский"],&mut self.rt.voice_locale,self.rt.voice.is_none()){
            if let Err(e)=self.persist_profile(){self.note(e);}
        }
        let r=if self.rt.voice_opt_in&&!self.smoke{Some(v.hit(665.,266.,326.,58.))}else{None};
        if r.as_ref().is_some_and(|r|r.is_pointer_button_down_on())&&self.rt.voice.is_none(){self.voice_press();}
        let listening=self.rt.voice_held;
        v.boxy(665.,266.,326.,58.,11.,if listening{GREEN}else if self.rt.voice_opt_in{SOFT}else{tint(14)});
        v.mid(828.,295.,16.,if listening{"Отпусти для распознавания"}else{"Удерживай для команды"},if self.rt.voice_opt_in{INK}else{MUTE});
        v.text(665.,345.,13.,v.fit(326.,13.,&self.rt.voice_note),MUTE);
        v.text(665.,385.,14.,"Допустимые команды",WHITE);
        let commands=if self.rt.voice_locale==1{["«Профиль <имя>»","«Включить / выключить подсветку»","«Включить / выключить вибрацию»","«Триггеры сопротивление / импульс / выключить»"]}else{["“Profile <name>”","“Light on / off”","“Haptics on / off”","“Triggers resistance / pulse / off”"]};
        for(i,c)in commands.into_iter().enumerate(){v.raw_text(665.,416.+i as f32*28.,13.,v.fit_raw(326.,13.,c),MUTE);}
        v.line(665.,526.,991.,526.,1.,tint(24));
        v.text(665.,550.,13.,"Распознавание Windows · локально.",WHITE);
        v.text(665.,577.,12.,"Нужен установленный языковой пакет.",MUTE);
        v.text(665.,601.,12.,"Микрофон работает только при удержании кнопки.",MUTE);
        v.text(665.,625.,12.,"Нет фона, сети или произвольных команд.",MUTE);
    }
}
