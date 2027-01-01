//! Bilingual interface. Preferences and the language selector belong to the UI only;
//! protocol names, endpoint IDs, process paths and profile names stay unmodified.
use std::{borrow::Cow,cell::Cell};

#[path="i18n_ui.rs"]
mod ui;
#[path="i18n_view.rs"]
mod view;
#[path="i18n_backend.rs"]
mod backend;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum Language {
    #[default]
    English,
    Russian,
}
impl Language {
    pub fn from_code(code:Option<&str>)->Self {if code==Some("ru"){Self::Russian}else{Self::English}}
    pub fn code(self)->&'static str {match self{Self::English=>"en",Self::Russian=>"ru"}}
    pub fn index(self)->usize {match self{Self::English=>0,Self::Russian=>1}}
    pub fn from_index(index:usize)->Self {if index==1{Self::Russian}else{Self::English}}
}
thread_local!{static CURRENT:Cell<Language>=const{Cell::new(Language::English)};}
pub fn set(language:Language){CURRENT.with(|current|current.set(language));}
pub fn language()->Language{CURRENT.with(Cell::get)}
pub fn tr(s:&str)->Cow<'_,str>{
    let translated=match language(){
        Language::English=>ui::translate(s).or_else(||view::translate(s)).or_else(||backend::translate(s)),
        Language::Russian=>backend::russian(s),
    };
    translated.map(Cow::Owned).unwrap_or(Cow::Borrowed(s))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn migration_defaults_to_english_and_saved_codes_roundtrip(){
        assert_eq!(Language::from_code(None),Language::English);
        assert_eq!(Language::from_code(Some("unknown")),Language::English);
        for language in [Language::English,Language::Russian]{
            assert_eq!(Language::from_code(Some(language.code())),language);
            assert_eq!(Language::from_index(language.index()),language);
        }
    }
    #[test]
    fn both_languages_dynamic_labels_and_unrecognized_names(){
        let old=language();set(Language::English);
        assert_eq!(tr("Источник и устройство"),"Source and device");
        assert_eq!(tr("Сигнал"),"Signal");
        assert_eq!(tr("12.5 мс"),"12.5 ms");
        assert_eq!(tr("Назначен: My profile"),"Assigned: My profile");
        assert_eq!(tr("foobar-user endpoint 55"),"foobar-user endpoint 55");
        set(Language::Russian);
        assert_eq!(tr("Источник и устройство"),"Источник и устройство");
        set(old);
    }
}
