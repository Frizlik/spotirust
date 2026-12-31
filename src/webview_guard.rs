//! Нативная защита от рекламных редиректов, попандеров и открытия вкладок в браузере
//! для встроенного WebView (Windows WebView2 через `ICoreWebView2`; кроссплатформенный фильтр URL).

/// Список рекламных, партнёрских и букмекерских доменов/фрагментов, которые всегда блокируются
/// в субфреймах и при попытках редиректа (Windows + unit-тесты; зеркально продублирован в `src/ios_auth.m`).
pub const BLOCKED_AD_FRAGMENTS: &[&str] = &[
    "aliexpress.",
    "alitems.",
    "s.click.",
    "doubleclick.",
    "googlesyndication.",
    "googleadservices.",
    "popads.",
    "popcash.",
    "exoclick.",
    "juicyads.",
    "onclickalgo.",
    "onclickperformance.",
    "highperformanceformat.",
    "adsterra.",
    "propellerads.",
    "hilltopads.",
    "clickadu.",
    "adskeeper.",
    "mgid.",
    "trafficjunky.",
    "traffichunt.",
    "bongacams.",
    "chaturbate.",
    "stripchat.",
    "bet365",
    "1xbet",
    "mostbet",
    "melbet",
    "fonbet",
    "parimatch",
    "winline",
    "olimpbet",
    "pin-up",
    "vavada",
    "stake.com",
    "bc.game",
    "jetcasino",
    "solcasino",
    "roxcasino",
    "t.me/",
    "vk.com/away",
];

/// JS-скрипт, внедряемый до создания документа во все фреймы (главный + все сторонние `<iframe>`),
/// глушит `window.open`, скрытые `<a>.click()` и прозрачные клик-ловушки поверх видео.
#[allow(dead_code)]
pub const ANTI_POPUNDER_INIT_JS: &str = r#"(function(){
if(window.__spAdGuardInstalled)return;
window.__spAdGuardInstalled=true;
try{
  Object.defineProperty(window,'open',{
    value:function(){return null;},
    writable:false,
    configurable:false
  });
}catch(_){
  try{window.open=function(){return null;};}catch(__){}
}
var BAD=[
  'aliexpress.','alitems.','s.click.','doubleclick.','googlesyndication.',
  'googleadservices.','popads.','popcash.','exoclick.','juicyads.',
  'onclickalgo.','onclickperformance.','highperformanceformat.','adsterra.',
  'propellerads.','hilltopads.','clickadu.','adskeeper.','mgid.',
  'trafficjunky.','traffichunt.','bongacams.','chaturbate.','stripchat.',
  'bet365','1xbet','mostbet','melbet','fonbet','parimatch','winline',
  'olimpbet','pin-up','vavada','stake.com','bc.game','t.me/','vk.com/away'
];
function isBadUrl(u){
  if(!u)return false;
  var s=String(u).toLowerCase();
  if(/^(aliexpress|itms-apps|tg|intent|market|ms-windows-store|whatsapp|viber):/i.test(s))return true;
  for(var i=0;i<BAD.length;i++){if(s.indexOf(BAD[i])!==-1)return true;}
  return false;
}
function isLocalOrigin(){
  try{
    var p=String(window.location.protocol||'').toLowerCase();
    var h=String(window.location.hostname||'').toLowerCase();
    return p==='dioxus:'||p==='wry:'||h==='127.0.0.1'||h==='localhost'||h==='dioxus.localhost'||h==='dioxus.index.html';
  }catch(_){return false;}
}
try{
  var origAnchorClick=HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click=function(){
    var href=String(this.href||'');
    var tgt=String(this.target||'').toLowerCase();
    if(tgt==='_blank'||tgt==='_top'||tgt==='_parent'||isBadUrl(href)||(!this.isConnected&&!isLocalOrigin())){
      return;
    }
    return origAnchorClick.apply(this,arguments);
  };
}catch(_){}
document.addEventListener('click',function(e){
  var el=e.target;
  if(!el)return;
  var a=(el.closest&&el.closest('a[href]'))||null;
  if(a){
    var href=String(a.href||a.getAttribute('href')||'');
    var tgt=String(a.target||'').toLowerCase();
    if(tgt==='_blank'||tgt==='_top'||tgt==='_parent'||isBadUrl(href)){
      e.preventDefault();
      e.stopImmediatePropagation();
      return;
    }
    if(!isLocalOrigin()&&/^https?:\/\//i.test(href)){
      try{
        var parsed=new URL(href,window.location.href);
        if(parsed.hostname&&parsed.hostname!==window.location.hostname){
          e.preventDefault();
          e.stopImmediatePropagation();
          return;
        }
      }catch(_){}
    }
  }
  if(!isLocalOrigin()&&el.nodeType===1){
    var tag=String(el.tagName||'').toUpperCase();
    if(tag!=='VIDEO'&&tag!=='BUTTON'&&tag!=='INPUT'&&tag!=='SELECT'&&tag!=='LABEL'&&tag!=='SVG'&&tag!=='PATH'){
      try{
        var cs=window.getComputedStyle(el);
        var rect=el.getBoundingClientRect();
        var hasVideo=!!document.querySelector('video,iframe');
        var isTransparent=(parseFloat(cs.opacity||'1')<=0.05)
          ||((cs.backgroundColor==='rgba(0, 0, 0, 0)'||cs.backgroundColor==='transparent')
             &&cs.backgroundImage==='none'
             &&!(el.innerText&&el.innerText.trim().length>0)
             &&!el.querySelector('button,svg,input,video,canvas'));
        var coversStage=rect.width>=window.innerWidth*0.6&&rect.height>=window.innerHeight*0.6;
        if(hasVideo&&isTransparent&&coversStage&&(cs.position==='fixed'||cs.position==='absolute')){
          e.preventDefault();
          e.stopImmediatePropagation();
          try{el.style.pointerEvents='none';}catch(__){}
        }
      }catch(_){}
    }
  }
},true);
})();"#;

/// Разрешённый локальный origin для навигации главного фрейма приложения.
pub fn is_allowed_main_frame_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.starts_with("dioxus://")
        || lower.starts_with("http://dioxus.")
        || lower.starts_with("https://dioxus.")
        || lower.starts_with("wry://")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("about:")
        || lower.starts_with("blob:")
        || lower.starts_with("data:")
}

/// Проверяет, ведёт ли URL на рекламный/партнёрский домен или внешнюю deep-link схему.
pub fn is_ad_or_blocked_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if let Some((scheme, _)) = lower.split_once(':') {
        let allowed_scheme = matches!(
            scheme,
            "http" | "https" | "about" | "blob" | "data" | "dioxus" | "wry"
        );
        if !allowed_scheme && !scheme.is_empty() {
            return true;
        }
    }
    BLOCKED_AD_FRAGMENTS.iter().any(|frag| lower.contains(frag))
}

/// Решает, разрешить ли навигацию субфрейма (`<iframe>`).
pub fn is_allowed_subframe_url(url: &str) -> bool {
    !is_ad_or_blocked_url(url)
}

/// Устанавливает нативные WebView2-перехватчики на Windows:
/// 1) `add_NewWindowRequested`: всегда `SetHandled(true)` — полностью блокирует открытие вкладок/окон браузера из iframe;
/// 2) `add_NavigationStarting`: разрешает навигацию главного фрейма только в пределах локального origin приложения;
/// 3) `add_FrameNavigationStarting`: блокирует рекламные и партнёрские URL в субфреймах;
/// 4) `AddScriptToExecuteOnDocumentCreated`: внедряет `ANTI_POPUNDER_INIT_JS` во все фреймы (включая кросс-доменные `<iframe>`).
#[cfg(all(target_os = "windows", feature = "desktop"))]
pub fn install_windows_webview2_guard() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }

    use webview2_com::{
        take_pwstr, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
        NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    };
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::System::WinRT::EventRegistrationToken;
    use wry::WebViewExtWindows;

    let ctx = dioxus::desktop::window();
    let controller = ctx.webview.controller();
    let Ok(webview2) = (unsafe { controller.CoreWebView2() }) else {
        eprintln!("[WebViewGuard] CoreWebView2() unavailable");
        return;
    };

    // 1. Блокируем все NewWindowRequested (window.open / target="_blank" из iframe-балансеров)
    let mut tok_new_win = EventRegistrationToken::default();
    let new_win_res = unsafe {
        webview2.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    let _ = args.Uri(&mut uri_ptr);
                    let uri = take_pwstr(uri_ptr);
                    eprintln!("[WebViewGuard] blocked NewWindowRequested: {uri}");
                    let _ = args.SetHandled(true);
                }
                Ok(())
            })),
            &mut tok_new_win,
        )
    };
    if let Err(e) = new_win_res {
        eprintln!("[WebViewGuard] add_NewWindowRequested failed: {e}");
    }

    // 2. Блокируем увод главного фрейма с локального origin приложения
    let mut tok_nav = EventRegistrationToken::default();
    let nav_res = unsafe {
        webview2.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    let _ = args.Uri(&mut uri_ptr);
                    let uri = take_pwstr(uri_ptr);
                    if !is_allowed_main_frame_url(&uri) || is_ad_or_blocked_url(&uri) {
                        eprintln!("[WebViewGuard] blocked main-frame nav: {uri}");
                        let _ = args.SetCancel(true);
                    }
                }
                Ok(())
            })),
            &mut tok_nav,
        )
    };
    if let Err(e) = nav_res {
        eprintln!("[WebViewGuard] add_NavigationStarting failed: {e}");
    }

    // 3. Блокируем рекламные/партнёрские переходы и внешние схемы внутри дочерних iframe
    let mut tok_frame = EventRegistrationToken::default();
    let frame_res = unsafe {
        webview2.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    let _ = args.Uri(&mut uri_ptr);
                    let uri = take_pwstr(uri_ptr);
                    if !is_allowed_subframe_url(&uri) {
                        eprintln!("[WebViewGuard] blocked subframe nav: {uri}");
                        let _ = args.SetCancel(true);
                    }
                }
                Ok(())
            })),
            &mut tok_frame,
        )
    };
    if let Err(e) = frame_res {
        eprintln!("[WebViewGuard] add_FrameNavigationStarting failed: {e}");
    }

    // 4. Внедряем anti-popunder JS во все будущие документы (главный + кросс-доменные iframe)
    let script_h = HSTRING::from(ANTI_POPUNDER_INIT_JS);
    let script_handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
        |res, _id| {
            if let Err(e) = res {
                eprintln!("[WebViewGuard] AddScriptToExecuteOnDocumentCreated err: {e}");
            }
            Ok(())
        },
    ));
    let script_res = unsafe {
        webview2.AddScriptToExecuteOnDocumentCreated(&script_h, &script_handler)
    };
    if let Err(e) = script_res {
        eprintln!("[WebViewGuard] AddScriptToExecuteOnDocumentCreated failed: {e}");
    } else {
        eprintln!("[WebViewGuard] Windows WebView2 ad/popunder protection installed");
    }
}

#[cfg(not(all(target_os = "windows", feature = "desktop")))]
pub fn install_windows_webview2_guard() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_local_main_frame_and_blocks_external_and_ad_urls() {
        assert!(is_allowed_main_frame_url("dioxus://index.html/"));
        assert!(is_allowed_main_frame_url("http://127.0.0.1:49152/stream"));
        assert!(is_allowed_main_frame_url("http://localhost:8080/"));
        assert!(is_allowed_main_frame_url("wry://localhost/"));
        assert!(!is_allowed_main_frame_url("https://aliexpress.ru/item/123"));
        assert!(!is_allowed_main_frame_url("https://evil-popup.example/"));
    }

    #[test]
    fn blocks_ad_domains_and_external_deep_links_in_subframes() {
        assert!(is_ad_or_blocked_url("https://s.click.aliexpress.com/e/_abc"));
        assert!(is_ad_or_blocked_url("https://alitems.co/g/12345"));
        assert!(is_ad_or_blocked_url("https://cdn.popads.net/pop.js"));
        assert!(is_ad_or_blocked_url("https://1xbet-mirror.com/promo"));
        assert!(is_ad_or_blocked_url("aliexpress://item/100500"));
        assert!(is_ad_or_blocked_url("itms-apps://apps.apple.com/app/id123"));
        assert!(is_ad_or_blocked_url("tg://resolve?domain=spam"));
        assert!(is_allowed_subframe_url("https://vidsrc.me/embed/movie/550"));
        assert!(is_allowed_subframe_url("https://alloha.tv/iframe/abc?season=1&episode=2"));
    }
}
