use super::*;
use crate::mod_catalog::{self,Catalog,ModEntry};
use std::collections::HashMap;

const FEATURES:[(&str,&str);7]=[("all","Все функции"),("triggers","Триггеры"),
    ("haptics","HD-отдача"),("rumble","Вибрация"),("lights","Подсветка"),("audio","Аудио"),("remap","Ремап")];
const SORTS:[(&str,&str);3]=[("updated","По обновлению"),("added","По добавлению"),("name","По названию A–Z")];

struct CoverTexture{href:String,texture:TextureHandle,stamp:u64}
pub(in crate::ui) struct ModsUi{
    catalog:Catalog,
    query:String,
    feature:String,
    tab:usize,
    sort:String,
    detail:Option<String>,
    textures:HashMap<String,CoverTexture>,
    stamp:u64,
    reset_scroll:bool,
}
impl ModsUi{
    pub(in crate::ui) fn new(smoke:bool)->Self{
        Self{catalog:Catalog::new(smoke),query:String::new(),feature:"all".into(),
            tab:0,sort:"updated".into(),detail:None,textures:HashMap::new(),stamp:0,reset_scroll:true}
    }
    pub(in crate::ui) fn open(&mut self){self.catalog.on_open();}
    pub(in crate::ui) fn close(&mut self){self.textures.clear();}
    pub(in crate::ui) fn busy(&self)->bool{self.catalog.loading}
    pub(in crate::ui) fn fixture(&mut self,shot:usize){
        self.query.clear();self.feature="all".into();self.detail=None;self.tab=0;self.sort="updated".into();self.reset_scroll=true;
        if shot==1{self.detail=self.catalog.entries.first().map(|e|e.id.clone());}
        else if shot==2{self.feature="triggers".into();}
        else if shot==3{self.query="not-a-real-catalog-entry".into();}
        else if shot==4{self.tab=1;}
    }
    fn refresh(&mut self){self.catalog.refresh();self.textures.clear();}
    fn texture(&mut self,ctx:&Context,id:&str,href:&str)->Option<TextureHandle>{
        if href.is_empty(){return None;}
        self.stamp=self.stamp.wrapping_add(1);
        if let Some(t)=self.textures.get_mut(id){
            if t.href==href{t.stamp=self.stamp;return Some(t.texture.clone());}
        }
        self.textures.remove(id);
        let c=self.catalog.cover(id)?;
        if c.width==0||c.height==0||c.width>2048||c.height>2048||
            (c.width as usize).checked_mul(c.height as usize)?.checked_mul(4)?!=c.rgba.len(){return None;}
        let color=ColorImage::from_rgba_unmultiplied([c.width as usize,c.height as usize],&c.rgba);
        let texture=ctx.load_texture(format!("mod-cover:{id}"),color,TextureOptions::LINEAR);
        while self.textures.len()>=16{
            if let Some(old)=self.textures.iter().min_by_key(|(_,v)|v.stamp).map(|(k,_)|k.clone()){self.textures.remove(&old);}else{break;}
        }
        self.textures.insert(id.to_owned(),CoverTexture{href:href.to_owned(),texture:texture.clone(),stamp:self.stamp});
        Some(texture)
    }
    fn filtered(&self)->Vec<usize>{
        let needle=self.query.trim().to_lowercase();
        let reference=date_day(&self.catalog.generated);
        let mut rows=self.catalog.entries.iter().enumerate().filter(|(_,entry)|{
            if !entry_feature(entry,&self.feature){return false;}
            let flags=recency(&entry.added,&entry.updated,reference);
            if self.tab==1&&!flags.0||self.tab==2&&!flags.1{return false;}
            entry_search(entry,&needle)
        }).map(|(i,_)|i).collect::<Vec<_>>();
        rows.sort_by(|a,b|{
            let a=&self.catalog.entries[*a];let b=&self.catalog.entries[*b];
            let cmp=match self.sort.as_str(){
                "name"=>game(a).to_lowercase().cmp(&game(b).to_lowercase()),
                "added"=>date_day(&b.added).cmp(&date_day(&a.added)),
                _=>date_day(&b.updated).or_else(||date_day(&b.added)).cmp(&date_day(&a.updated).or_else(||date_day(&a.added))),
            };
            cmp.then_with(||game(a).to_lowercase().cmp(&game(b).to_lowercase())).then_with(||a.id.cmp(&b.id))
        });
        rows
    }
}

fn game(e:&ModEntry)->&str{if e.game.trim().is_empty(){e.title.as_str()}else{e.game.as_str()}}
fn entry_feature(entry:&ModEntry,feature:&str)->bool{
    feature=="all"||entry.tags.iter().any(|tag|tag==feature)
}
fn entry_search(entry:&ModEntry,needle:&str)->bool{
    needle.is_empty()||[&entry.title,&entry.game,&entry.author,&entry.summary,&entry.description]
        .into_iter().chain(entry.games.iter()).any(|v|v.to_lowercase().contains(needle))
}
fn feature_label(tag:&str)->String{
    FEATURES.iter().find(|(id,_)|*id==tag).map(|(_,name)|i18n::tr(name).into_owned()).unwrap_or_else(||tag.to_owned())
}
fn date_parts(s:&str)->Option<(i64,usize,i64)>{
    let s=s.get(..10)?;
    if s.get(4..5)!=Some("-")||s.get(7..8)!=Some("-"){return None;}
    let y=s.get(..4)?.parse::<i64>().ok()?;let m=s.get(5..7)?.parse::<usize>().ok()?;let d=s.get(8..10)?.parse::<i64>().ok()?;
    if !(1970..=9999).contains(&y)||!(1..=12).contains(&m){return None;}
    let leap=y%4==0&&(y%100!=0||y%400==0);
    let days=[31,if leap{29}else{28},31,30,31,30,31,31,30,31,30,31];
    if d<=0||d>days[m-1]{return None;}
    Some((y,m,d))
}
fn date_day(s:&str)->Option<i64>{
    let(y,m,d)=date_parts(s)?;let p=y-1;
    let leap=y%4==0&&(y%100!=0||y%400==0);
    let before=[0,31,59,90,120,151,181,212,243,273,304,334][m-1];
    Some(p*365+p/4-p/100+p/400+before+d+if leap&&m>2{1}else{0})
}
fn date_text(s:&str)->Option<String>{
    let(y,m,d)=date_parts(s)?;
    let en=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
    let ru=["янв.","фев.","мар.","апр.","мая","июн.","июл.","авг.","сен.","окт.","ноя.","дек."];
    Some(if i18n::language()==Language::Russian{format!("{d} {} {y}",ru[m-1])}else{format!("{} {d}, {y}",en[m-1])})
}
fn recency(added:&str,updated:&str,reference:Option<i64>)->(bool,bool){
    let Some(reference)=reference else{return(false,false)};
    let a=date_day(added);let u=date_day(updated);
    let recent=|date:Option<i64>|date.is_some_and(|d|(0..=30).contains(&(reference-d)));
    (recent(a),recent(u)&&u.is_some_and(|d|a.is_none_or(|a|d>a)))
}
fn crop_uv(size:[usize;2],rect:Rect)->Rect{
    let src=size[0].max(1) as f32/size[1].max(1) as f32;let dest=rect.width()/rect.height().max(1.);
    if src>dest {let w=(dest/src).clamp(0.,1.);Rect::from_min_max(pos2((1.-w)/2.,0.),pos2((1.+w)/2.,1.))}
    else{let h=(src/dest).clamp(0.,1.);Rect::from_min_max(pos2(0.,(1.-h)/2.),pos2(1.,(1.+h)/2.))}
}
fn contain(size:[usize;2],rect:Rect)->Rect{
    let src=vec2(size[0].max(1) as f32,size[1].max(1) as f32);
    Rect::from_center_size(rect.center(),src*(rect.width()/src.x).min(rect.height()/src.y))
}
fn short_text(p:&Painter,font:FontId,width:f32,text:&str)->String{
    let mut s=text.replace(['\n','\r','\t']," ");
    if p.layout_no_wrap(s.clone(),font.clone(),WHITE).size().x<=width{return s;}
    // The original value is retained in the card tooltip. Use a real ellipsis.
    while !s.is_empty() && p.layout_no_wrap(format!("{s}…"),font.clone(),WHITE).size().x>width{s.pop();}
    format!("{s}…")
}
struct Card{
    id:String,game:String,title:String,author:String,cover:String,tags:Vec<String>,is_new:bool,is_updated:bool
}
impl Card{
    fn new(e:&ModEntry,reference:Option<i64>)->Self{
        let(is_new,is_updated)=recency(&e.added,&e.updated,reference);
        Self{id:e.id.clone(),game:game(e).to_owned(),title:e.title.clone(),author:e.author.clone(),
            cover:e.cover_href.clone(),tags:e.tags.clone(),is_new,is_updated}
    }
}
struct Detail{
    id:String,game:String,title:String,author:String,cover:String,tags:Vec<String>,transports:Vec<String>,
    added:String,updated:String,description:String,summary:String,requires:String,note:String,
    source:String,link:String,source_link:String,
}
impl Detail{
    fn new(e:&ModEntry)->Self{
        Self{id:e.id.clone(),game:game(e).to_owned(),title:e.title.clone(),author:e.author.clone(),cover:e.cover_href.clone(),
            tags:e.tags.clone(),transports:e.transports.clone(),added:e.added.clone(),updated:e.updated.clone(),
            description:e.description.clone(),summary:e.summary.clone(),requires:e.requires.clone(),note:e.note.clone(),
            source:e.source.clone(),link:e.link.clone(),source_link:e.source_link.clone()}
    }
}
fn placeholder(p:&Painter,rect:Rect,k:f32,game:&str){
    p.rect_filled(rect,0.,C::from_rgb(23,29,40));
    let center=rect.center();
    let c=C::from_rgb(70,91,115);
    // Restrained unbranded controller outline for entries without a supplied cover.
    let gp=Rect::from_center_size(center-vec2(0.,9.*k),vec2(54.*k,27.*k));
    p.rect_stroke(gp,10.*k,Stroke::new(1.7*k,c),StrokeKind::Inside);
    let left=gp.left_center()+vec2(15.*k,0.);let right=gp.right_center()-vec2(15.*k,0.);
    p.line_segment([left-vec2(4.*k,0.),left+vec2(4.*k,0.)],Stroke::new(1.7*k,c));
    p.line_segment([left-vec2(0.,4.*k),left+vec2(0.,4.*k)],Stroke::new(1.7*k,c));
    p.circle_filled(right-vec2(2.*k,2.*k),1.8*k,c);p.circle_filled(right+vec2(3.*k,2.*k),1.8*k,c);
    let font=FontId::proportional(11.*k);
    p.text(center+vec2(0.,20.*k),Align2::CENTER_CENTER,short_text(p,font.clone(),rect.width()-20.*k,game),font,MUTE);
}
fn card_paint(ui:&mut Ui,rect:Rect,k:f32,card:&Card,texture:Option<&TextureHandle>)->bool{
    let r=ui.interact(rect,Id::new(("catalog-card",&card.id)),Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let p=ui.painter();
    p.rect_filled(rect,9.*k,C::from_rgb(28,32,40));
    let cover=Rect::from_min_max(rect.min+vec2(k,k),pos2(rect.right()-k,rect.top()+108.*k));
    let cp=p.with_clip_rect(cover);
    if let Some(t)=texture{cp.image(t.id(),cover,crop_uv(t.size(),cover),WHITE);}else{placeholder(&cp,cover,k,&card.game);}
    if card.is_updated||card.is_new{
        let label=i18n::tr(if card.is_updated{"ОБНОВЛЕНО"}else{"НОВОЕ"});
        let font=FontId::proportional(10.*k);
        let galley=p.layout_no_wrap(label.to_string(),font.clone(),GREEN);
        let badge=Rect::from_min_size(cover.min+vec2(9.*k,8.*k),vec2(galley.size().x+18.*k,24.*k));
        p.rect_filled(badge,7.*k,C::from_rgb(32,65,62));
        p.text(badge.center(),Align2::CENTER_CENTER,label,font,GREEN);
    }
    let title_font=FontId::new(16.*k,FontFamily::Name("bold".into()));
    let sub_font=FontId::proportional(12.*k);
    let title=short_text(p,title_font.clone(),rect.width()-28.*k,&card.game);
    let subtitle=format!("{}  ·  {}",card.title,card.author);
    p.text(rect.left_top()+vec2(14.*k,127.*k),Align2::LEFT_CENTER,title,title_font,WHITE);
    p.text(rect.left_top()+vec2(14.*k,149.*k),Align2::LEFT_CENTER,short_text(p,sub_font.clone(),rect.width()-28.*k,&subtitle),sub_font,MUTE);
    let mut x=rect.left()+13.*k;
    let limit=if card.tags.len()>3{2}else{3};
    let mut shown=0;
    for tag in card.tags.iter().take(limit){
        let label=feature_label(tag);let font=FontId::proportional(11.*k);
        let size=p.layout_no_wrap(label.clone(),font.clone(),SOFT).size().x+17.*k;
        if x+size>rect.right()-30.*k{break;}
        let badge=Rect::from_min_size(pos2(x,rect.top()+163.*k),vec2(size,23.*k));
        p.rect_filled(badge,6.*k,C::from_rgb(38,53,66));
        p.text(badge.center(),Align2::CENTER_CENTER,label,font,SOFT);x+=size+6.*k;shown+=1;
    }
    if card.tags.len()>shown{
        let remaining=format!("+{}",card.tags.len()-shown);
        let font=FontId::proportional(11.*k);
        let size=p.layout_no_wrap(remaining.clone(),font.clone(),MUTE).size().x+14.*k;
        if x+size<=rect.right()-28.*k{
            let b=Rect::from_min_size(pos2(x,rect.top()+163.*k),vec2(size,23.*k));
            p.rect_filled(b,6.*k,C::from_rgb(36,43,55));p.text(b.center(),Align2::CENTER_CENTER,remaining,font,MUTE);
        }
    }
    let c=if r.hovered()||r.has_focus(){SOFT}else{MUTE};
    let arrow=rect.right_bottom()-vec2(16.*k,16.*k);
    p.line_segment([arrow-vec2(2.*k,4.*k),arrow+vec2(2.*k,0.)],Stroke::new(1.4*k,c));
    p.line_segment([arrow+vec2(2.*k,0.),arrow-vec2(2.*k,-4.*k)],Stroke::new(1.4*k,c));
    p.rect_stroke(rect,9.*k,Stroke::new(k,if r.hovered(){SOFT.gamma_multiply(0.75)}else{tint(25)}),StrokeKind::Inside);
    let clicked=r.clicked();
    r.on_hover_text(format!("{}\n{} · {}",card.game,card.title,card.author));
    clicked
}

impl App{
    pub(super) fn mods_page(&mut self,v:&mut View){
        self.mods.catalog.poll();
        if self.smoke&&self.shot==1&&self.mods.detail.is_none(){
            self.mods.detail=self.mods.catalog.entries.first().map(|e|e.id.clone());
        }
        if let Some(id)=self.mods.detail.as_deref(){
            if let Some(e)=self.mods.catalog.entries.iter().find(|e|e.id==id){
                let detail=Detail::new(e);
                self.mod_details(v,detail);
                return;
            }
            self.mods.detail=None;
        }
        v.text(253.,101.,14.,"Интеграции DualSense от сообщества",MUTE);
        v.boxy(250.,122.,361.,39.,8.,tint(10));v.stroke(250.,122.,361.,39.,8.,tint(28));
        let search_rect=v.rect(264.,125.,332.,33.);let search_font=v.font(14.,false);
        let search=v.ui.put(search_rect,TextEdit::singleline(&mut self.mods.query)
            .frame(false).font(search_font).hint_text(i18n::tr("Поиск игр или модов…").into_owned()));
        if search.changed(){self.mods.reset_scroll=true;}
        let options=FEATURES.iter().map(|(id,name)|(id.to_string(),i18n::tr(name).into_owned())).collect::<Vec<_>>();
        if v.choice_dropdown("mods-features",621.,122.,155.,"Функции",&options,&mut self.mods.feature,true,
            self.smoke&&self.shot==2,"Все функции"){self.mods.reset_scroll=true;}
        let busy=self.mods.catalog.loading;
        if v.btn(786.,122.,229.,if busy{"Обновление…"}else{"Обновить каталог"},false,!busy){self.mods.refresh();}
        // Compact filter tabs retain the guide's ordered hierarchy.
        let count=self.mods.catalog.entries.len();
        let tabs=[format!("{} · {count}",i18n::tr("Все моды")),i18n::tr("Недавно добавлены").into_owned(),i18n::tr("Обновлённые").into_owned()];
        let xs=[250.,379.,505.];let ws=[119.,124.,112.];
        for (i,label) in tabs.iter().enumerate(){
            let r=v.hit(xs[i],174.,ws[i],29.);
            if r.clicked(){self.mods.tab=i;self.mods.reset_scroll=true;}
            let chosen=self.mods.tab==i;
            if chosen||r.hovered(){v.boxy(xs[i],174.,ws[i],28.,6.,if chosen{C::from_rgb(41,57,74)}else{tint(14)});}
            v.raw_mid(xs[i]+ws[i]/2.,187.,12.,v.fit_raw(ws[i]-8.,12.,label),if chosen{WHITE}else{MUTE});
        }
        let sorts=SORTS.iter().map(|(id,label)|{
            let shown=i18n::tr(label);
            let shown=if i18n::language()==Language::Russian{shown.into_owned()}else{format!("{}: {shown}",i18n::tr("Сортировка"))};
            (id.to_string(),shown)
        }).collect::<Vec<_>>();
        if v.choice_dropdown("mods-sort",797.,167.,218.,"Сортировка",&sorts,&mut self.mods.sort,true,false,"Сортировка"){self.mods.reset_scroll=true;}
        let list=v.rect(250.,214.,765.,405.);
        let k=v.k;
        let rows=self.mods.filtered();
        let total=rows.len();
        let reference=date_day(&self.mods.catalog.generated);
        let mut opened=None;
        let mut visible=(0,0);
        let reset=std::mem::take(&mut self.mods.reset_scroll);
        if total>0{
            let ctx=v.ui.ctx().clone();
            v.ui.scope_builder(UiBuilder::new().max_rect(list).layout(Layout::top_down(Align::Min)),|ui|{
                ui.set_clip_rect(list);
                ui.set_min_width(list.width());
                ui.spacing_mut().item_spacing=vec2(0.,14.*k);
                let mut area=ScrollArea::vertical().id_salt("mods-grid").max_height(list.height()).auto_shrink([false,false]);
                if reset{area=area.vertical_scroll_offset(0.);}
                area.show_rows(ui,194.*k,(total+2)/3,|ui,range|{
                    for row in range{
                        let w=(ui.available_width()-24.*k).max(3.)/3.;
                        let (rect,_)=ui.allocate_exact_size(vec2(3.*w+24.*k,194.*k),Sense::hover());
                        for col in 0..3{
                            let idx=row*3+col;if idx>=total{break;}
                            let card=Card::new(&self.mods.catalog.entries[rows[idx]],reference);
                            let r=Rect::from_min_size(rect.min+vec2(col as f32*(w+12.*k),0.),vec2(w,194.*k));
                            if !ui.clip_rect().intersects(r){continue;}
                            if visible.1==0{visible.0=idx;} visible.1=idx+1;
                            let texture=self.mods.texture(&ctx,&card.id,&card.cover);
                            if card_paint(ui,r,k,&card,texture.as_ref()){opened=Some(card.id);}
                        }
                    }
                });
            });
        }else{
            v.glass(250.,216.,765.,403.);
            let (title,body)=if busy{("Загрузка каталога…","Получаем описание модов.")}
                else if count==0&&self.mods.catalog.error.is_some(){("Каталог недоступен","Проверь соединение и обнови каталог.")}
                else if count==0{("Нет модов","В каталоге пока ничего нет.")}
                else{("Ничего не найдено","Попробуй изменить поиск или фильтр.")};
            v.mid(632.,378.,20.,title,WHITE);
            v.mid(632.,410.,14.,body,MUTE);
            if total==0&&count>0&&v.btn(535.,442.,194.,"Сбросить фильтры",false,true){
                self.mods.query.clear();self.mods.feature="all".into();self.mods.tab=0;self.mods.reset_scroll=true;
            }
        }
        if let Some(id)=opened{self.mods.detail=Some(id);}
        let summary=if total==0{format!("{} 0 / {count}",i18n::tr("Показано"))}
            else{format!("{} {}–{} / {total}",i18n::tr("Показано"),visible.0+1,visible.1)};
        v.raw_text(253.,636.,11.,summary,MUTE);
        let attribution=if self.smoke{i18n::tr("Тестовый каталог · синтетические данные").into_owned()}
            else{format!("DSX-Mods · {} — Paliverse",i18n::tr("Каталог сообщества"))};
        v.raw_text(253.,652.,11.,attribution,MUTE);
        let state=if self.mods.catalog.error.is_some()&&self.mods.catalog.cached{"Офлайн · кэш каталога"}
            else if self.mods.catalog.cached{"Сохранённый каталог"}else if busy{"Обновление…"}
            else if self.mods.catalog.error.is_some(){"Ошибка обновления"}else{"Каталог"};
        let date=date_text(&self.mods.catalog.generated).unwrap_or_else(||"—".into());
        v.raw_end(1012.,652.,11.,format!("{}: {date}",i18n::tr(state)),if self.mods.catalog.error.is_some(){MUTE}else{SOFT});
        if let Some(error)=self.mods.catalog.error.as_deref(){v.ui.interact(v.rect(737.,632.,278.,30.),Id::new("mods-cache-note"),Sense::hover()).on_hover_text(i18n::tr(error));}
    }
    fn mod_details(&mut self,v:&mut View,d:Detail){
        if v.hit(250.,88.,260.,30.).clicked(){self.mods.detail=None;return;}
        v.text(254.,105.,14.,"‹  К каталогу",SOFT);
        v.glass(250.,126.,765.,527.);
        let cover=v.rect(274.,151.,398.,224.);
        v.p().rect_filled(cover,5.*v.k,C::from_rgb(9,13,19));
        if let Some(t)=self.mods.texture(v.ui.ctx(),&d.id,&d.cover){
            v.p().image(t.id(),contain(t.size(),cover),Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),WHITE);
        }else{placeholder(v.p(),cover,v.k,&d.game);}
        let detail_title=short_text(v.p(),v.font(25.,true),288.*v.k,&d.title);
        v.raw_text(700.,181.,25.,detail_title,WHITE);
        v.raw_text(700.,211.,15.,v.fit_raw(288.,15.,&d.game),WHITE);
        let by=format!("{} {}",i18n::tr("Автор"),d.author);
        v.raw_text(700.,236.,13.,v.fit_raw(288.,13.,&by),MUTE);
        let (date,label)=if let Some(updated)=date_text(&d.updated){(Some(updated),"Обновлено")}
            else{(date_text(&d.added),"Добавлено")};
        if let Some(date)=date{v.raw_text(700.,262.,13.,format!("{} {date}",i18n::tr(label)),GREEN);}
        let compact=d.tags.len()>3;
        for (i,tag) in d.tags.iter().take(6).enumerate(){
            let label=if compact{feature_label(tag)}else{match tag.as_str(){
                "triggers"=>i18n::tr("Адаптивные триггеры").into_owned(),
                "lights"=>i18n::tr("Подсветка и LED игрока").into_owned(),
                "haptics"=>i18n::tr("Тактильная отдача").into_owned(),_=>feature_label(tag)}};
            let x=if compact{700.+(i%2)as f32*146.}else{700.};
            let y=296.+(if compact{i/2}else{i})as f32*24.;
            v.raw_text(x,y,14.,v.fit_raw(if compact{142.}else{288.},14.,&label),SOFT);
        }
        let protocols=d.transports.iter().map(|t|match t.as_str(){"udp"=>"UDP".into(),"pipe"=>i18n::tr("Именованный канал").into_owned(),"virtual-dualsense"=>i18n::tr("Виртуальный DualSense").into_owned(),_=>t.clone()}).collect::<Vec<String>>().join(" · ");
        let protocol=format!("{}: {}",i18n::tr("Протокол"),if protocols.is_empty(){"—"}else{protocols.as_str()});
        v.raw_text(700.,370.,12.,v.fit_raw(288.,12.,&protocol),MUTE);
        let source=format!("{} · {}",i18n::tr("Интеграция DualSense"),if d.source.is_empty(){i18n::tr("Мод сообщества").into_owned()}else{d.source.clone()});
        v.raw_text(275.,422.,13.,v.fit_raw(683.,13.,&source),MUTE);
        v.line(274.,454.,991.,454.,1.,tint(25));
        v.text(275.,481.,18.,"О моде",WHITE);
        let desc=if d.description.trim().is_empty(){d.summary.clone()}else{d.description.clone()};
        let desc=if desc.trim().is_empty(){i18n::tr("Описание не предоставлено.").into_owned()}else{desc};
        let dr=v.rect(275.,497.,713.,70.);
        let font=v.font(14.,false);
        let note=if d.note.trim().is_empty(){String::new()}else{format!("\n\n{}: {}",i18n::tr("Примечание"),d.note)};
        v.ui.scope_builder(UiBuilder::new().max_rect(dr).layout(Layout::top_down(Align::Min)),|ui|{
            ui.set_clip_rect(dr);
            ui.set_max_width(dr.width());
            ScrollArea::vertical().id_salt(("mod-description",&d.id)).max_height(dr.height()).auto_shrink([false,false]).show(ui,|ui|{
                ui.label(RichText::new(format!("{desc}{note}")).font(font).color(MUTE));
            });
        });
        let requirement=if d.requires.trim().is_empty(){i18n::tr("Требования не указаны").into_owned()}
            else{format!("{}: {}",i18n::tr("Требования"),d.requires)};
        v.raw_text(275.,584.,11.,v.fit_raw(365.,11.,&requirement),MUTE);
        v.end(989.,584.,11.,"Совместимость с KuroSense не проверена",SOFT);
        let main_ok=mod_catalog::allowed_link(&d.link);
        let source_ok=!d.source_link.is_empty()&&mod_catalog::allowed_link(&d.source_link)&&d.source_link!=d.link;
        if v.btn(274.,603.,185.,"Открыть мод ↗",true,main_ok)&&!self.smoke{v.ui.ctx().open_url(OpenUrl::new_tab(d.link.clone()));}
        if source_ok&&v.btn(469.,603.,146.,"Исходники ↗",false,true)&&!self.smoke{v.ui.ctx().open_url(OpenUrl::new_tab(d.source_link.clone()));}
        v.raw_end(989.,624.,11.,i18n::tr("Только ссылки · без автоустановки"),MUTE);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn all_catalog_features_and_game_aliases_are_searchable(){
        let mut entry=ModEntry::default();
        entry.title="Fixture mod".into();entry.game="Primary game".into();
        entry.games=vec!["Primary game".into(),"Other Racing Title".into(),"Game Alias".into()];
        assert!(entry_search(&entry,""));
        assert!(entry_search(&entry,"racing title"));assert!(entry_search(&entry,"game alias"));
        assert!(entry_search(&entry,"fixture"));assert!(!entry_search(&entry,"not present"));
        assert!(entry_feature(&entry,"all"));
        for (id,_) in FEATURES.iter().skip(1){
            assert!(!entry_feature(&entry,id));entry.tags.push(id.to_string());
            assert!(entry_feature(&entry,id));
        }
        assert_eq!(entry.tags.len(),6);
    }
    #[test]
    fn accurate_dates_and_recent_badges(){
        assert_eq!(date_day("2024-03-01").unwrap()-date_day("2024-02-29").unwrap(),1);
        assert!(date_day("2025-02-29").is_none());
        assert!(date_day("2026-12-31T06:00:00Z").is_some());
        let now=date_day("2026-12-31");
        assert_eq!(recency("2026-12-20","2026-12-20",now),(true,false));
        assert_eq!(recency("2026-01-01","2026-12-16",now),(false,true));
        assert_eq!(recency("2027-01-01","2027-01-12",now),(false,false));
        assert_eq!(recency("2026-12-20","2026-12-23",None),(false,false));
    }
    #[test]
    fn card_crop_and_detail_containment_are_separate(){
        let card=Rect::from_min_size(Pos2::ZERO,vec2(240.,108.));
        let uv=crop_uv([1920,1080],card);
        assert!(uv.height()<1.);assert_eq!(uv.width(),1.);
        let rect=contain([1920,1080],card);
        assert_eq!(rect.height(),108.);assert!(rect.width()<240.);
    }
}
