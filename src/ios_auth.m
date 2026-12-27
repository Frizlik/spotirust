// Native iOS in-app WKWebView authentication sheet for SpotiRust.
// Automatically captures:
//   mode == 0 (Spotify): HttpOnly cookie `sp_dc` from WKHTTPCookieStore
//   mode == 1 (Yandex):  OAuth `access_token` from redirect URL / location.hash

#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>
#import <objc/runtime.h>
#import <stdlib.h>
#import <string.h>

// MARK: - Native iOS Audio Session (Playback even in Silent mode & Lock Screen) + WKWebView Configuration

static void spotirust_activate_playback_session(void) {
    AVAudioSession *session = [AVAudioSession sharedInstance];
    NSError *err = nil;
    [session setCategory:AVAudioSessionCategoryPlayback
                    mode:AVAudioSessionModeDefault
                 options:0
                   error:&err];
    [session setActive:YES error:&err];
}

void spotirust_ios_configure_audio(void) {
    if ([NSThread isMainThread]) {
        spotirust_activate_playback_session();
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_activate_playback_session();
        });
    }
}

@interface WKWebView (SpotiRustAudio)
- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration;
@end

@implementation WKWebView (SpotiRustAudio)

+ (void)load {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        // 1. Swizzle WKWebView initWithFrame:configuration: using an init-family selector
        //    so ARC ownership is exact and Dioxus/wry's main WKWebView automatically allows
        //    inline media playback without user gesture blocks and edge-to-edge safe-area layout.
        Class wkClass = [WKWebView class];
        Method origMethod = class_getInstanceMethod(wkClass, @selector(initWithFrame:configuration:));
        Method swizMethod = class_getInstanceMethod(wkClass, @selector(initWithSpotiRustFrame:configuration:));
        if (origMethod && swizMethod) {
            method_exchangeImplementations(origMethod, swizMethod);
        }

        // 2. Activate AVAudioSessionCategoryPlayback at launch and keep it active across
        //    foreground switches & phone call / Siri interruptions.
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_activate_playback_session();
            NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
            [nc addObserverForName:UIApplicationDidBecomeActiveNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            spotirust_activate_playback_session();
                        }];
            [nc addObserverForName:AVAudioSessionInterruptionNotification
                            object:[AVAudioSession sharedInstance]
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            NSNumber *typeVal = note.userInfo[AVAudioSessionInterruptionTypeKey];
                            if (typeVal && typeVal.unsignedIntegerValue == AVAudioSessionInterruptionTypeEnded) {
                                spotirust_activate_playback_session();
                            }
                        }];
        });
    });
}

- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration {
    WKWebViewConfiguration *cfg = configuration ? configuration : [[WKWebViewConfiguration alloc] init];
    cfg.allowsInlineMediaPlayback = YES;
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    self = [self initWithSpotiRustFrame:frame configuration:cfg];
    if (self) {
        self.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
        self.scrollView.bounces = NO;
        self.opaque = NO;
        self.backgroundColor = [UIColor blackColor];
        self.scrollView.backgroundColor = [UIColor blackColor];
    }
    return self;
}

@end

static NSString * _Nullable spotirust_extract_access_token(NSString * _Nullable urlStr) {
    if (!urlStr || urlStr.length == 0) {
        return nil;
    }
    NSString *queryPart = nil;
    NSRange hashRange = [urlStr rangeOfString:@"#"];
    if (hashRange.location != NSNotFound) {
        queryPart = [urlStr substringFromIndex:hashRange.location + 1];
    } else {
        NSRange qRange = [urlStr rangeOfString:@"?"];
        if (qRange.location != NSNotFound) {
            queryPart = [urlStr substringFromIndex:qRange.location + 1];
        }
    }
    if (!queryPart || queryPart.length == 0) {
        return nil;
    }

    NSArray<NSString *> *pairs = [queryPart componentsSeparatedByString:@"&"];
    for (NSString *pair in pairs) {
        NSRange eq = [pair rangeOfString:@"="];
        if (eq.location == NSNotFound) {
            continue;
        }
        NSString *key = [pair substringToIndex:eq.location];
        if ([key isEqualToString:@"access_token"]) {
            NSString *rawVal = [pair substringFromIndex:eq.location + 1];
            NSString *decoded = [rawVal stringByRemovingPercentEncoding];
            if (!decoded) {
                decoded = rawVal;
            }
            NSString *clean = [decoded stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
            if (clean.length >= 20) {
                return clean;
            }
        }
    }
    return nil;
}

static UIViewController * _Nullable spotirust_top_view_controller(void) {
    UIWindow *keyWindow = nil;
    NSSet<UIScene *> *scenes = UIApplication.sharedApplication.connectedScenes;
    for (UIScene *scene in scenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) {
            continue;
        }
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (w.isKeyWindow && w.rootViewController != nil) {
                keyWindow = w;
                break;
            }
        }
        if (keyWindow != nil && ws.activationState == UISceneActivationStateForegroundActive) {
            break;
        }
    }
    if (!keyWindow) {
        for (UIScene *scene in scenes) {
            if (![scene isKindOfClass:[UIWindowScene class]]) {
                continue;
            }
            UIWindowScene *ws = (UIWindowScene *)scene;
            for (UIWindow *w in ws.windows) {
                if (!w.isHidden && w.rootViewController != nil) {
                    keyWindow = w;
                    break;
                }
            }
            if (keyWindow != nil) {
                break;
            }
        }
    }

    UIViewController *top = keyWindow.rootViewController;
    while (top.presentedViewController != nil && !top.presentedViewController.isBeingDismissed) {
        top = top.presentedViewController;
    }
    return top;
}

@interface SpotiRustAuthViewController : UIViewController <WKNavigationDelegate, WKUIDelegate, UIAdaptivePresentationControllerDelegate>
@property (nonatomic, strong) WKWebView *webView;
@property (nonatomic, strong) UIActivityIndicatorView *spinner;
@property (nonatomic, copy) NSString *initialURL;
@property (nonatomic, assign) int mode;
@property (nonatomic, assign) int timeoutSecs;
@property (nonatomic, strong) NSTimer *pollTimer;
@property (nonatomic, strong) NSTimer *timeoutTimer;
@property (nonatomic, assign) BOOL finished;
@property (nonatomic, copy) void (^completion)(NSString * _Nullable token);
@end

@implementation SpotiRustAuthViewController

- (instancetype)initWithURL:(NSString *)url
                       mode:(int)mode
                timeoutSecs:(int)timeoutSecs
                 completion:(void (^)(NSString * _Nullable token))completion {
    self = [super initWithNibName:nil bundle:nil];
    if (self) {
        _initialURL = [url copy];
        _mode = mode;
        _timeoutSecs = timeoutSecs > 10 ? timeoutSecs : 240;
        _completion = [completion copy];
        _finished = NO;
    }
    return self;
}

- (void)viewDidLoad {
    [super viewDidLoad];

    self.view.backgroundColor = [UIColor colorWithRed:0.07 green:0.07 blue:0.07 alpha:1.0];
    self.title = (self.mode == 0) ? @"Вход в Spotify" : @"Вход в Яндекс Музыку";

    UIBarButtonItem *closeBtn = [[UIBarButtonItem alloc]
        initWithTitle:@"Закрыть"
                style:UIBarButtonItemStyleDone
               target:self
               action:@selector(onCloseTapped)];
    closeBtn.tintColor = (self.mode == 0)
        ? [UIColor colorWithRed:0.114 green:0.725 blue:0.329 alpha:1.0]
        : [UIColor colorWithRed:1.0 green:0.80 blue:0.0 alpha:1.0];
    self.navigationItem.rightBarButtonItem = closeBtn;

    self.spinner = [[UIActivityIndicatorView alloc] initWithActivityIndicatorStyle:UIActivityIndicatorViewStyleMedium];
    self.spinner.color = [UIColor whiteColor];
    self.spinner.hidesWhenStopped = YES;
    self.navigationItem.leftBarButtonItem = [[UIBarButtonItem alloc] initWithCustomView:self.spinner];

    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    // Isolated session store so fresh sign-in never gets stuck on stale/logged-out cookies.
    config.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    config.allowsInlineMediaPlayback = YES;
    if (@available(iOS 14.0, *)) {
        config.defaultWebpagePreferences.allowsContentJavaScript = YES;
    }

    self.webView = [[WKWebView alloc] initWithFrame:CGRectZero configuration:config];
    self.webView.translatesAutoresizingMaskIntoConstraints = NO;
    self.webView.navigationDelegate = self;
    self.webView.UIDelegate = self;
    self.webView.opaque = NO;
    self.webView.backgroundColor = self.view.backgroundColor;
    self.webView.scrollView.backgroundColor = self.view.backgroundColor;
    // Standard Mobile Safari UA prevents OAuth providers from blocking embedded WebViews.
    self.webView.customUserAgent = @"Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";

    [self.view addSubview:self.webView];
    [NSLayoutConstraint activateConstraints:@[
        [self.webView.topAnchor constraintEqualToAnchor:self.view.safeAreaLayoutGuide.topAnchor],
        [self.webView.leadingAnchor constraintEqualToAnchor:self.view.leadingAnchor],
        [self.webView.trailingAnchor constraintEqualToAnchor:self.view.trailingAnchor],
        [self.webView.bottomAnchor constraintEqualToAnchor:self.view.bottomAnchor],
    ]];

    NSURL *targetURL = [NSURL URLWithString:self.initialURL];
    if (targetURL) {
        [self.spinner startAnimating];
        [self.webView loadRequest:[NSURLRequest requestWithURL:targetURL]];
    }

    __weak typeof(self) weakSelf = self;
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.6 repeats:YES block:^(NSTimer * _Nonnull timer) {
        __strong typeof(weakSelf) strongSelf = weakSelf;
        if (!strongSelf || strongSelf.finished) {
            [timer invalidate];
            return;
        }
        [strongSelf pollForToken];
    }];

    self.timeoutTimer = [NSTimer scheduledTimerWithTimeInterval:(NSTimeInterval)self.timeoutSecs repeats:NO block:^(NSTimer * _Nonnull timer) {
        __strong typeof(weakSelf) strongSelf = weakSelf;
        if (strongSelf && !strongSelf.finished) {
            [strongSelf finishWithToken:nil dismissModal:YES];
        }
    }];
}

- (void)dealloc {
    [self.pollTimer invalidate];
    [self.timeoutTimer invalidate];
    if (!self.finished && self.completion) {
        self.finished = YES;
        void (^cb)(NSString * _Nullable) = self.completion;
        self.completion = nil;
        cb(nil);
    }
}

- (void)onCloseTapped {
    [self finishWithToken:nil dismissModal:YES];
}

- (void)presentationControllerDidDismiss:(UIPresentationController *)presentationController {
    [self finishWithToken:nil dismissModal:NO];
}

- (void)finishWithToken:(NSString * _Nullable)token dismissModal:(BOOL)dismissModal {
    if (self.finished) {
        return;
    }
    self.finished = YES;

    [self.pollTimer invalidate];
    self.pollTimer = nil;
    [self.timeoutTimer invalidate];
    self.timeoutTimer = nil;

    self.webView.navigationDelegate = nil;
    self.webView.UIDelegate = nil;
    [self.webView stopLoading];

    void (^cb)(NSString * _Nullable) = self.completion;
    self.completion = nil;

    if (dismissModal && self.presentingViewController != nil) {
        [self.presentingViewController dismissViewControllerAnimated:YES completion:^{
            if (cb) {
                cb(token);
            }
        }];
    } else {
        if (cb) {
            cb(token);
        }
    }
}

- (void)pollForToken {
    if (self.finished) {
        return;
    }
    if (self.mode == 0) {
        __weak typeof(self) weakSelf = self;
        [self.webView.configuration.websiteDataStore.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> * _Nonnull cookies) {
            __strong typeof(weakSelf) strongSelf = weakSelf;
            if (!strongSelf || strongSelf.finished) {
                return;
            }
            for (NSHTTPCookie *cookie in cookies) {
                if ([cookie.name isEqualToString:@"sp_dc"]) {
                    NSString *domain = cookie.domain.lowercaseString ?: @"";
                    NSString *val = [cookie.value stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
                    if ([domain containsString:@"spotify.com"] && val.length >= 20) {
                        [strongSelf finishWithToken:val dismissModal:YES];
                        return;
                    }
                }
            }
        }];
    } else {
        NSString *currentURL = self.webView.URL.absoluteString;
        NSString *tok = spotirust_extract_access_token(currentURL);
        if (tok) {
            [self finishWithToken:tok dismissModal:YES];
            return;
        }
        __weak typeof(self) weakSelf = self;
        [self.webView evaluateJavaScript:@"window.location.href" completionHandler:^(id _Nullable result, NSError * _Nullable error) {
            __strong typeof(weakSelf) strongSelf = weakSelf;
            if (!strongSelf || strongSelf.finished || error != nil) {
                return;
            }
            if ([result isKindOfClass:[NSString class]]) {
                NSString *jsTok = spotirust_extract_access_token((NSString *)result);
                if (jsTok) {
                    [strongSelf finishWithToken:jsTok dismissModal:YES];
                }
            }
        }];
    }
}

// MARK: - WKNavigationDelegate

- (void)webView:(WKWebView *)webView
decidePolicyForNavigationAction:(WKNavigationAction *)navigationAction
                decisionHandler:(void (^)(WKNavigationActionPolicy))decisionHandler {
    NSURL *reqURL = navigationAction.request.URL;
    if (self.mode == 1) {
        NSString *urlStr = reqURL.absoluteString;
        NSString *tok = spotirust_extract_access_token(urlStr);
        if (tok) {
            decisionHandler(WKNavigationActionPolicyCancel);
            [self finishWithToken:tok dismissModal:YES];
            return;
        }
    }
    // Prevent installed Spotify / Yandex apps from hijacking login via custom URL schemes
    NSString *scheme = reqURL.scheme.lowercaseString;
    if (scheme.length > 0 &&
        ![scheme isEqualToString:@"http"] &&
        ![scheme isEqualToString:@"https"] &&
        ![scheme isEqualToString:@"about"] &&
        ![scheme isEqualToString:@"data"] &&
        ![scheme isEqualToString:@"blob"]) {
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    decisionHandler(WKNavigationActionPolicyAllow);
}

- (void)webView:(WKWebView *)webView didStartProvisionalNavigation:(WKNavigation *)navigation {
    [self.spinner startAnimating];
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    [self.spinner stopAnimating];
    [self pollForToken];
}

- (void)webView:(WKWebView *)webView didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self.spinner stopAnimating];
}

- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self.spinner stopAnimating];
}

// MARK: - WKUIDelegate (keep target="_blank" OAuth popups inside the same WebView)

- (WKWebView *)webView:(WKWebView *)webView
createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
           forNavigationAction:(WKNavigationAction *)navigationAction
                windowFeatures:(WKWindowFeatures *)windowFeatures {
    if (navigationAction.targetFrame == nil && navigationAction.request.URL != nil) {
        [webView loadRequest:navigationAction.request];
    }
    return nil;
}

@end

// MARK: - C FFI exported to Rust

char * _Nullable spotirust_ios_auth_capture(const char *url_utf8, int mode, int timeout_secs) {
    if (url_utf8 == NULL) {
        return NULL;
    }
    // Must be called from a background thread (spawn_blocking in Rust) so we don't deadlock main UI queue.
    if ([NSThread isMainThread]) {
        return NULL;
    }

    NSString *urlString = [NSString stringWithUTF8String:url_utf8];
    if (!urlString) {
        return NULL;
    }

    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    __block char *captured = NULL;

    dispatch_async(dispatch_get_main_queue(), ^{
        UIViewController *presenter = spotirust_top_view_controller();
        if (!presenter) {
            dispatch_semaphore_signal(sem);
            return;
        }

        SpotiRustAuthViewController *authVC = [[SpotiRustAuthViewController alloc]
            initWithURL:urlString
                   mode:mode
            timeoutSecs:timeout_secs
             completion:^(NSString * _Nullable token) {
                 if (token && token.length > 0) {
                     const char *utf8 = [token UTF8String];
                     if (utf8) {
                         captured = strdup(utf8);
                     }
                 }
                 dispatch_semaphore_signal(sem);
             }];

        UINavigationController *nav = [[UINavigationController alloc] initWithRootViewController:authVC];
        nav.modalPresentationStyle = UIModalPresentationPageSheet;
        nav.overrideUserInterfaceStyle = UIUserInterfaceStyleDark;
        nav.presentationController.delegate = authVC;

        UINavigationBarAppearance *appearance = [[UINavigationBarAppearance alloc] init];
        [appearance configureWithOpaqueBackground];
        appearance.backgroundColor = [UIColor colorWithRed:0.07 green:0.07 blue:0.07 alpha:1.0];
        appearance.titleTextAttributes = @{ NSForegroundColorAttributeName: [UIColor whiteColor] };
        nav.navigationBar.standardAppearance = appearance;
        nav.navigationBar.scrollEdgeAppearance = appearance;

        [presenter presentViewController:nav animated:YES completion:nil];
    });

    int64_t waitSecs = (timeout_secs > 10 ? (int64_t)timeout_secs : 240) + 15;
    dispatch_time_t waitUntil = dispatch_time(DISPATCH_TIME_NOW, waitSecs * NSEC_PER_SEC);
    dispatch_semaphore_wait(sem, waitUntil);

    return captured;
}

void spotirust_ios_free_str(char * _Nullable ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
