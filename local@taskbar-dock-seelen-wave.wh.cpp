// ==WindhawkMod==
// @id              taskbar-dock-seelen-wave
// @name              Taskbar Dock Animation (Seelen wave)
// @name:zh-CN        任务栏 Dock 动画
// @name:ja-JP        タスクバー Dock アニメーション
// @name:ko-KR        작업 표시줄 Dock 애니메이션
// @name:pt-BR        Animação Dock da Barra de Tarefas
// @name:it-IT        Animazione Dock della Barra delle applicazioni
// @description       Animates taskbar icons on mouse hover like in macOS
// @description:uk-UA Анімація іконок панелі завдань, як в macOS, при наведенні
// @description:zh-CN 类似 macOS 的任务栏图标悬停动画
// @description:ja-JP macOS のように、マウスホバーでタスクバーアイコンをアニメーション表示します
// @description:ko-KR macOS처럼 마우스를 올리면 작업 표시줄 아이콘이 애니메이션됩니다
// @description:pt-BR Anima os ícones da barra de tarefas ao passar o mouse, como no macOS
// @description:it-IT Anima le icone della barra delle applicazioni al passaggio del mouse, come su macOS
// @version           1.9.8-seelenwave
// @author            Ph0en1x-dev
// @github            https://github.com/Ph0en1x-dev
// @include           explorer.exe
// @architecture      x86-64
// @compilerOptions -lole32 -loleaut32 -lruntimeobject -lshcore -lwindowsapp -luser32
// ==/WindhawkMod==

// ==WindhawkModReadme==
/*
# Taskbar Dock Animation

This mod adds a macOS-like taskbar animation.
The current version is **Beta-Testing** and not yet fully stable.

**Requires Windows 11 or newer to function.**

---

### ⚠️ Known Issues & Limitations
* Icons are sometimes clipped by the taskbar.
* Upscaled icons may appear slightly blurry.

"Taskbar height and icon size" Users: If you are using this mod to create a minimalistic taskbar, please keep the Max Scale at or below 130% to avoid clipping issues. This recommendation applies to other scaling mods as well.
Dell / Alienware Users: If you encounter specific issues on these devices, please reach out to me directly or open an issue so we can investigate together.
StartAllBack Compatibility: This mod does not and will not support StartAllBack. Supporting it would require a complete rewrite of the codebase, which is currently out of scope.
Feedback: Feel free to suggest new animation ideas or curves in the mod topic or via direct message!

You can experiment with the **radius** value to achieve the best result for your setup until proper fixes for the issues above are found.

---

## 🖼️ Preview
![Taskbar Dock Animation Preview](https://raw.githubusercontent.com/Ph0en1x-dev/Hlam/refs/heads/main/Screen-recording-2025-11-06-155028.gif)
*/
// ==/WindhawkModReadme==


// ==WindhawkModSettings==
/*
- AnimationType: 0
  $name: Animation Curve
  $name:uk-UA: Крива анімації
  $name:zh-CN: 动画曲线
  $name:ja-JP: アニメーション曲線
  $name:ko-KR: 애니메이션 곡선
  $name:pt-BR: Curva de animação
  $name:it-IT: Curva di animazione
  $description: Choose the feel of the scaling (0 = Cosine (Smooth), 1 = Linear, 2 = Exponential (Snappy)
  $description:uk-UA: Оберіть тип анімації (0 = Косинус (Плавно), 1 = Лінійна, 2 = Експоненціальна (Швидко)
  $description:zh-CN: 选择缩放的动画感觉（0=余弦（平滑），1=线性，2=指数（更灵敏））
  $description:ja-JP: 拡大縮小の動き方を選択（0=コサイン（滑らか）、1=線形、2=指数（キビキビ））
  $description:ko-KR: 확대/축소 애니메이션 느낌 선택 (0=코사인(부드러움), 1=선형, 2=지수(빠릿함))
  $description:pt-BR: Escolha o tipo de escala (0 = Cosseno (suave), 1 = Linear, 2 = Exponencial (rápido))
  $description:it-IT: Scegli il tipo di scala (0 = Coseno (fluida), 1 = Lineare, 2 = Esponenziale (reattiva))
- MaxScale: 130
  $name: Maximum scale (%)
  $name:uk-UA: Максимальний розмір (%)
  $name:zh-CN: 最大缩放（%）
  $name:ja-JP: 最大倍率（%）
  $name:ko-KR: 최대 확대 비율(%)
  $name:pt-BR: Escala máxima (%)
  $name:it-IT: Scala massima (%)
  $description: How large an icon can grow (e.g., 160 = +60%)
  $description:uk-UA: Наскільки сильно іконка може збільшитись (напр., 160 = +60%)
  $description:zh-CN: 图标最大可放大到多少（例如 160 = 增加 60%）
  $description:ja-JP: "アイコンの最大拡大率（例: 160 = +60%）"
  $description:ko-KR: "아이콘이 커질 수 있는 최대 크기 (예: 160 = +60%)"
  $description:pt-BR: "Até quanto o ícone pode aumentar (ex.: 160 = +60%)"
  $description:it-IT: "Quanto può ingrandirsi un’icona (es.: 160 = +60%)"
- EffectRadius: 100
  $name: Effect radius (px)
  $name:uk-UA: Радіус ефекту (пкс)
  $name:zh-CN: 效果半径（像素）
  $name:ja-JP: 効果半径（px）
  $name:ko-KR: 효과 반경(px)
  $name:pt-BR: Raio do efeito (px)
  $name:it-IT: Raggio dell’effetto (px)
  $description: Distance from the cursor where the animation is applied
  $description:uk-UA: Дистанція від курсора, на якій застосовується анімація
  $description:zh-CN: 距离光标多远范围内应用动画
  $description:ja-JP: カーソルからの距離に応じてアニメーションを適用します
  $description:ko-KR: 커서로부터 애니메이션이 적용되는 거리
  $description:pt-BR: Distância do cursor em que a animação é aplicada
  $description:it-IT: Distanza dal cursore entro cui si applica l’animazione
- SpacingFactor: 50
  $name: Spacing sensitivity (%)
  $name:uk-UA: Чутливість до проміжку (%)
  $name:zh-CN: 间距灵敏度（%）
  $name:ja-JP: 間隔の感度（%）
  $name:ko-KR: 간격 민감도(%)
  $name:pt-BR: Sensibilidade do espaçamento (%)
  $name:it-IT: Sensibilità spaziatura (%)
  $description: How much neighboring icons move apart during animation (default 50%)
  $description:uk-UA: Наскільки сусідні іконки розсуваються під час анімації (за замовчуванням 50%)
  $description:zh-CN: 动画时相邻图标拉开的程度（默认 50%）
  $description:ja-JP: アニメーション中に隣のアイコンが離れる度合い（既定 50%）
  $description:ko-KR: 애니메이션 중 인접 아이콘이 벌어지는 정도(기본 50%)
  $description:pt-BR: Quanto os ícones vizinhos se afastam durante a animação (padrão 50%)
  $description:it-IT: Quanto si allontanano le icone vicine durante l’animazione (predef. 50%)
- BounceDelay: 500
  $name: Bounce start delay (ms)
  $name:uk-UA: Затримка початку "дихання" (мс)
  $name:zh-CN: 弹跳开始延迟（毫秒）
  $name:ja-JP: バウンス開始遅延（ms）
  $name:ko-KR: 바운스 시작 지연(ms)
  $name:pt-BR: Atraso para iniciar o bounce (ms)
  $name:it-IT: Ritardo di inizio bounce (ms)
  $description: How long to wait after the cursor stops before starting the idle "breathing" animation (default 100ms)
  $description:uk-UA: Скільки чекати після зупинки курсора перед початком анімації "дихання" (за замовчуванням 100мс)
  $description:zh-CN: 光标停止后等待多久开始“呼吸”动画（默认 100ms）
  $description:ja-JP: カーソル停止後、待機時の「呼吸」アニメを開始するまでの遅延（既定 100ms）
  $description:ko-KR: 커서가 멈춘 뒤 ‘호흡’ 애니메이션을 시작하기까지 대기 시간(기본 100ms)
  $description:pt-BR: Quanto esperar após o cursor parar antes de iniciar a animação “respirar” (padrão 100ms)
  $description:it-IT: Quanto attendere dopo che il cursore si ferma prima di avviare l’animazione “respiro” (predef. 100ms)
- FocusDuration: 150
  $name: Focus animation duration (ms)
  $name:uk-UA: Тривалість анімації фокусу (мс)
  $name:zh-CN: 聚焦动画时长（毫秒）
  $name:ja-JP: フォーカスアニメ時間（ms）
  $name:ko-KR: 포커스 애니메이션 지속 시간(ms)
  $name:pt-BR: Duração da animação de foco (ms)
  $name:it-IT: Durata animazione focus (ms)
  $description: Duration of the fade-in and fade-out animation (default 150ms)
  $description:uk-UA: Тривалість анімації плавного з'явлення та згасання (за замовчуванням 150мс)
  $description:zh-CN: 淡入/淡出动画时长（默认 150ms）
  $description:ja-JP: フェードイン/アウトの時間（既定 150ms）
  $description:ko-KR: 페이드 인/아웃 애니메이션 지속 시간(기본 150ms)
  $description:pt-BR: Duração do fade-in e fade-out (padrão 150ms)
  $description:it-IT: Durata della dissolvenza in entrata/uscita (predef. 150ms)
- MirrorForTopTaskbar: false
  $name: Mirror animation for top taskbar
  $name:uk-UA: Дзеркальна анімація для верхньої панелі
  $name:zh-CN: 顶部任务栏镜像动画
  $name:ja-JP: 上部タスクバー用に反転
  $name:ko-KR: 상단 작업 표시줄용 반전
  $name:pt-BR: Espelhar animação para barra no topo
  $name:it-IT: Specchia animazione per barra in alto
  $description: Enable this if your taskbar is at the top of the screen to make icons animate downwards.
  $description:uk-UA: Увімкніть, якщо ваша панель завдань знаходиться вгорі, щоб іконки анімувалися вниз.
  $description:zh-CN: 如果任务栏在屏幕顶部，启用此项让图标向下动画。
  $description:ja-JP: タスクバーが画面上部にある場合、アイコンを下方向に動かすために有効化します。
  $description:ko-KR: 작업 표시줄이 화면 상단에 있을 때 아이콘이 아래로 움직이도록 합니다.
  $description:pt-BR: Ative se a barra de tarefas estiver no topo para animar os ícones para baixo.
  $description:it-IT: Attiva se la barra è in alto per animare le icone verso il basso.
- DisableVerticalBounce: false
  $name: Disable vertical "bounce" animation
  $name:uk-UA: Вимкнути вертикальне "дихання"
  $name:zh-CN: 禁用垂直“弹跳”动画
  $name:ja-JP: 垂直バウンスを無効化
  $name:ko-KR: 수직 바운스 애니메이션 비활성화
  $name:pt-BR: Desativar bounce vertical
  $name:it-IT: Disattiva bounce verticale
  $description: Disables the up/down "breathing" animation. Useful for vertical taskbars.
  $description:uk-UA: Вимикає анімацію "дихання" вгору/вниз. Корисно для вертикальних панелей.
  $description:zh-CN: 禁用上下“呼吸”动画。对垂直任务栏有用。
  $description:ja-JP: 上下の「呼吸」アニメを無効化します。縦型タスクバーに便利です。
  $description:ko-KR: 위/아래 ‘호흡’ 애니메이션을 비활성화합니다. 세로 작업 표시줄에 유용합니다.
  $description:pt-BR: Desativa a animação de “respirar” para cima/baixo. Útil para barras verticais.
  $description:it-IT: Disattiva l’animazione “respiro” su/giù. Utile per barre verticali.
- TaskbarLabelsMode: false
  $name: Taskbar Labels Compatibility
  $name:uk-UA: Сумісність із підписами (Labels)
  $name:zh-CN: 任务栏标签兼容模式
  $name:ja-JP: タスクバーラベル互換
  $name:ko-KR: 작업 표시줄 라벨 호환
  $name:pt-BR: Compatibilidade com rótulos
  $name:it-IT: Compatibilità etichette
  $description: Enable this if your taskbar shows window titles (rectangular icons) to fix animation centering.
  $description:uk-UA: Увімкніть, якщо ваша панель завдань відображає назви вікон (прямокутні кнопки), щоб виправити центрування.
  $description:zh-CN: 若任务栏显示窗口标题（矩形按钮），启用此项以修正动画居中。
  $description:ja-JP: タスクバーにウィンドウ名（矩形ボタン）が表示される場合、中央揃えを修正するために有効化します。
  $description:ko-KR: 작업 표시줄에 창 제목(직사각형 버튼)이 표시될 때 애니메이션 중앙 정렬을 수정합니다.
  $description:pt-BR: Ative se a barra mostrar títulos de janelas (ícones retangulares) para corrigir o alinhamento.
  $description:it-IT: Abilita se la barra mostra i titoli delle finestre (pulsanti rettangolari) per correggere la centratura.
- ExcludeSystemButtonsMode: 0
  $name: Exclude system buttons
  $name:uk-UA: Ігнорувати системні кнопки
  $name:zh-CN: 排除系统按钮
  $name:ja-JP: システムボタンを除外
  $name:ko-KR: 시스템 버튼 제외
  $name:pt-BR: Excluir botões do sistema
  $name:it-IT: Escludi pulsanti di sistema
  $description: 0=Animate all, 1=Exclude Start, 2=Exclude Start/Search/TaskView/Widgets, 3=Animate apps only
  $description:uk-UA: 0=Анімація всього, 1=Без анімації Start, 2=Без Start/Search/TaskView/Widgets, 3=Анімація тільки іконок застосунків
  $description:zh-CN: 0=全部动画，1=排除开始，2=排除开始/搜索/任务视图/小组件，3=仅应用图标动画
  $description:ja-JP: 0=すべてアニメ、1=スタート除外、2=スタート/検索/タスクビュー/ウィジェット除外、3=アプリのみ
  $description:ko-KR: 0=전체, 1=시작 제외, 2=시작/검색/작업 보기/위젯 제외, 3=앱만
  $description:pt-BR: 0=Animar tudo, 1=Excluir Iniciar, 2=Excluir Iniciar/Pesquisa/Visão de tarefas/Widgets, 3=Somente apps
  $description:it-IT: 0=Anima tutto, 1=Escludi Start, 2=Escludi Start/Ricerca/Task View/Widget, 3=Solo app
- LerpSpeed: 60
  $name: Smoothing (Lerp speed)
  $name:uk-UA: Плавність (швидкість Lerp)
  $name:zh-CN: 平滑度（Lerp 速度）
  $name:ja-JP: スムージング（Lerp 速度）
  $name:ko-KR: 부드러움(Lerp 속도)
  $name:pt-BR: Suavização (velocidade do Lerp)
  $name:it-IT: Smussamento (velocità Lerp)
  $description: Higher = snappier, lower = smoother. 0 = disabled (direct)
  $description:uk-UA: Більше = швидше, менше = плавніше. 0 = вимкнути (напряму)
  $description:zh-CN: 越高越灵敏，越低越平滑。0=禁用（直接应用）
  $description:ja-JP: 大きいほどキビキビ、小さいほど滑らか。0=無効（直接適用）
  $description:ko-KR: 높을수록 빠릿함, 낮을수록 부드러움. 0=비활성화(직접)
  $description:pt-BR: Maior = mais rápido, menor = mais suave. 0 = desativado (direto)
  $description:it-IT: Più alto = più reattivo, più basso = più fluido. 0 = disattivato (diretto)
- DisableBounce: false
  $name: Disable bounce effect
  $name:uk-UA: Вимкнути bounce ефект
  $name:zh-CN: 禁用弹跳效果
  $name:ja-JP: バウンス効果を無効化
  $name:ko-KR: 바운스 효과 비활성화
  $name:pt-BR: Desativar efeito bounce
  $name:it-IT: Disattiva effetto bounce
  $description: Disables the idle "breathing" bounce entirely
  $description:uk-UA: Повністю вимикає bounce ("дихання")
  $description:zh-CN: 完全禁用空闲时的“呼吸”弹跳
  $description:ja-JP: 待機時の「呼吸」バウンスを完全に無効化します
  $description:ko-KR: 대기 상태 ‘호흡’ 바운스를 완전히 비활성화합니다
  $description:pt-BR: Desativa totalmente o bounce ocioso (“respirar”)
  $description:it-IT: Disattiva completamente il bounce inattivo (“respiro”)
*/
// ==/WindhawkModSettings==


#include <windhawk_utils.h>
#undef GetCurrentTime
#include <windows.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Input.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Input.h>
#include <vector>
#include <atomic>
#include <functional>
#include <cmath>
#include <map>
#include <algorithm>
#include <chrono>
#include <unordered_map>
#include <unordered_set>
#include <cstdint>
#include <winrt/Windows.UI.Xaml.Automation.h>

using namespace winrt::Windows::UI::Xaml;
using namespace winrt::Windows::UI::Xaml::Media;
using namespace winrt::Windows::UI::Xaml::Automation;

// Settings container
struct {
    int animationType;
    double maxScale;
    int effectRadius;
    double spacingFactor;
    int bounceDelay;
    double focusDuration;
    bool mirrorAnimation;
    bool disableVerticalBounce;
    bool taskbarLabelsMode;
    int excludeSystemButtonsMode;
    double lerpSpeed;
    bool disableBounce;
} g_settings;


// Global flags
std::atomic<bool> g_taskbarViewDllLoaded = false;
std::atomic<bool> g_hooksApplied = false;
// Set first thing in Wh_ModBeforeUninit: from then on nothing may attach the frame handler again, because Windhawk
// removes the pointer hooks only after BeforeUninit returns and a handler left attached would outlive the DLL.
std::atomic<bool> g_unloading = false;

// Animation Loop Globals
winrt::event_token g_renderingToken;
std::atomic<bool> g_isRenderingHooked = false;
std::atomic<void*> g_activeContextKey = nullptr;
std::chrono::steady_clock::time_point g_lastSignificantMoveTime;
const double MOUSE_STOP_THRESHOLD = 0.5;

// Bounce Animation Globals
std::atomic<double> g_lastMouseX = -1.0;
std::atomic<bool> g_isBouncing = false;
std::chrono::steady_clock::time_point g_bounceStartTime;
const double BOUNCE_PERIOD_MS = 1200.0;
const double BOUNCE_SCALE_AMOUNT = 0.05;
const double BOUNCE_TRANSLATE_Y = -4.0;

// Focus/Fade Animation Globals
std::atomic<bool> g_isMouseInside = false;
std::atomic<double> g_animationIntensity = 0.0;
std::chrono::steady_clock::time_point g_lastRenderTime;

struct IconAnimState {
    double waveVel = 0.0;
    double appliedScale = 1.0;
    double appliedX = 0.0;
    double appliedPopY = 0.0;
    double waveScale = 1.0;
    double waveTranslateX = 0.0;
};

// Per-monitor context
struct TaskbarIconInfo {
    winrt::weak_ref<FrameworkElement> element;
    double originalCenterX = 0.0;
    double elementWidth = 0.0;
    IconAnimState state;
};

struct HostSignature {
    int count = -1;
    double width = -1.0;
    uint64_t orderHash = 0;
};

struct DockAnimationContext {
    bool isInitialized = false;
    winrt::weak_ref<FrameworkElement> taskbarFrame;
    winrt::weak_ref<FrameworkElement> iconHost;
    std::vector<TaskbarIconInfo> icons;

    HostSignature lastSig;
    std::chrono::steady_clock::time_point lastDirtyCheck{};
};

// One context per monitor (keyed by XAML instance pointer)
std::map<void*, DockAnimationContext> g_contexts;

// Prototypes
void LoadSettings();
void ApplyAnimation(double mouseX, DockAnimationContext& ctx, double intensity, double dtSec);
void InitializeAnimationHooks(void* pThis, FrameworkElement const& taskbarFrame);
void OnTaskbarPointerMoved(void* pThis_key, Input::PointerRoutedEventArgs const& args);
void OnTaskbarPointerExited(void* pThis_key);
void ResetAllIconScales(std::vector<TaskbarIconInfo>& icons);
void RefreshIconPositions(DockAnimationContext& ctx);
void OnCompositionTargetRendering(winrt::Windows::Foundation::IInspectable const&,
                                  winrt::Windows::Foundation::IInspectable const&);

HMODULE GetTaskbarViewModuleHandle();
bool HookTaskbarViewDllSymbols(HMODULE module);
static bool RebaseIconGeometryFast(DockAnimationContext& ctx);

// Simple visual tree helpers
FrameworkElement EnumChildElements(
    FrameworkElement element,
    std::function<bool(FrameworkElement)> enumCallback) {
    int childrenCount = VisualTreeHelper::GetChildrenCount(element);
    for (int i = 0; i < childrenCount; i++) {
        auto child = VisualTreeHelper::GetChild(element, i).try_as<FrameworkElement>();
        if (!child) continue;
        if (enumCallback(child)) return child;
    }
    return nullptr;
}

FrameworkElement FindChildByClassName(FrameworkElement element,
                                          PCWSTR className) {
    if (!element) return nullptr;
    return EnumChildElements(element, [className](FrameworkElement child) {
        return winrt::get_class_name(child) == className;
    });
}

// Animation math (cosine falloff)
double CalculateScale(double distance, double radius, double maxScale) {
    if (distance > radius) return 1.0;
    
    double t = distance / radius;
    double factor = 0.0;
    
    switch (g_settings.animationType) {
        case 1: // Linear
            factor = 1.0 - t;
            break;
        case 2: // Exponential
            factor = pow(1.0 - t, 3);
            break;
        case 0: // Cosine
        default:
            factor = (cos(t * 3.14159) + 1.0) / 2.0;
            break;
    }
    if (factor < 0) factor = 0;
    return (maxScale - 1.0) * factor + 1.0;
}

static bool g_dockSettled = false;

// Shared motion spec (round 1): springs x'' = k(to - x) - c x', mass 1.
// QUICK drives the hover wave (grow, follow, shrink).
static constexpr double kQuickK = 520.0, kQuickC = 43.0;
static constexpr double kMaxFrameDt = 0.032;     // clamp a stalled frame so nothing jumps
static constexpr double kSettlePx = 0.25;        // settle when within this many px of the target...
static constexpr double kSettleVelPx = 3.0;      // ...and slower than this (px/s)

// The frame hook forces redraws, so it only runs while something is moving.
static void WakeRenderLoop() {
    if (g_unloading) return;
    g_dockSettled = false;
    if (!g_isRenderingHooked.exchange(true)) {
        g_lastRenderTime = std::chrono::steady_clock::now();
        g_renderingToken = Media::CompositionTarget::Rendering(OnCompositionTargetRendering);
    }
}

// Launch / activate hops, one per clicked icon, so a second click elsewhere never cuts the first one short.
struct PopAnim {
    winrt::weak_ref<FrameworkElement> element;
    void* key = nullptr;
    std::chrono::steady_clock::time_point start;
    int hops = 1;
    double height = 12.0;
};
static std::vector<PopAnim> g_pops;

static FrameworkElement FindNamedDescendant(FrameworkElement const& root, PCWSTR name) {
    if (!root) return nullptr;
    int c = VisualTreeHelper::GetChildrenCount(root);
    for (int i = 0; i < c; i++) {
        auto ch = VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
        if (!ch) continue;
        if (ch.Name() == name) return ch;
        auto deep = FindNamedDescendant(ch, name);
        if (deep) return deep;
    }
    return nullptr;
}

static bool IsAppRunning(FrameworkElement const& button) {
    auto dot = FindNamedDescendant(button, L"RunningIndicator");
    return dot && dot.Visibility() == Visibility::Visible && dot.Opacity() > 0.05;
}

// Bounce on left click, using the routed event so handled clicks still count.
static std::vector<std::pair<winrt::weak_ref<FrameworkElement>, void*>> g_popHooked;
static winrt::Windows::UI::Xaml::Input::PointerEventHandler g_popHandler{nullptr};
// 1.9.4: the handler is boxed ONCE and the same object goes to AddHandler and RemoveHandler. box_value on a
// delegate makes a new wrapper per call, so 1.9.3 and older removed nothing: after an unload the handler stayed on
// every dock icon and the next click on one called into the unloaded DLL (Explorer crash 2026-11-21 14:50, AV in
// Windows.UI.Xaml.dll reading the delegate vtable of the old DLL).
static winrt::Windows::Foundation::IInspectable g_popHandlerBoxed{nullptr};

// 1.9.8 (Holo Start, 2026-11-30): Windows' own Start is disabled on this PC; the Start button opens Holo Start
// (D:\apps\HoloStart) by posting the registered message HoloStart.Toggle to its main window. No-op if it isn't running.
static bool IsHoloStartButton(FrameworkElement const& el) {
    try {
        winrt::Windows::UI::Xaml::DependencyObject cur = el;
        for (int i = 0; i < 4 && cur; i++) {
            auto fe = cur.try_as<FrameworkElement>();
            if (fe) {
                std::wstring aid(AutomationProperties::GetAutomationId(fe));
                std::wstring nm(fe.Name());
                if (_wcsicmp(aid.c_str(), L"StartButton") == 0 || _wcsicmp(nm.c_str(), L"StartButton") == 0) return true;
            }
            cur = VisualTreeHelper::GetParent(cur);
        }
    } catch (...) {
    }
    return false;
}

static void HoloStartToggle() {
    static UINT msg = RegisterWindowMessageW(L"HoloStart.Toggle");
    HWND h = FindWindowW(L"HoloStart.Main", nullptr);
    if (!h || !msg) return;
    DWORD pid = 0;
    GetWindowThreadProcessId(h, &pid);
    if (pid) AllowSetForegroundWindow(pid);
    PostMessageW(h, msg, 0, 0);
}

static void OnDockPointerReleased(winrt::Windows::Foundation::IInspectable const& sender,
                                  winrt::Windows::UI::Xaml::Input::PointerRoutedEventArgs const& args) {
    try {
        auto el = sender.try_as<FrameworkElement>();
        if (!el) return;
        auto kind = args.GetCurrentPoint(el).Properties().PointerUpdateKind();
        if (kind != winrt::Windows::UI::Input::PointerUpdateKind::LeftButtonReleased) return;
        if (IsHoloStartButton(el)) HoloStartToggle();
        void* key = winrt::get_abi(el);
        // Already in the air: let the current hop finish instead of restarting it from the ground.
        for (auto const& p : g_pops) {
            if (p.key == key) return;
        }
        if (g_pops.size() >= 8) return;
        bool running = IsAppRunning(el);
        PopAnim p;
        p.element = winrt::make_weak(el);
        p.key = key;
        p.hops = running ? 1 : 3;
        p.height = running ? 12.0 : 26.0;
        p.start = std::chrono::steady_clock::now();
        g_pops.push_back(std::move(p));
        WakeRenderLoop();
    } catch (...) {
    }
}

static void HookPopClick(FrameworkElement const& el) {
    void* key = winrt::get_abi(el);
    // Drop entries whose button is gone, so the list doesn't grow as apps come and go.
    g_popHooked.erase(std::remove_if(g_popHooked.begin(), g_popHooked.end(),
                                     [](auto const& h) { return !h.first.get(); }),
                      g_popHooked.end());
    for (auto const& h : g_popHooked) {
        if (h.second == key) return;
    }
    if (!g_popHandlerBoxed) {
        g_popHandler = winrt::Windows::UI::Xaml::Input::PointerEventHandler(&OnDockPointerReleased);
        g_popHandlerBoxed = winrt::box_value(g_popHandler);
    }
    el.AddHandler(UIElement::PointerReleasedEvent(), g_popHandlerBoxed, true);
    g_popHooked.emplace_back(winrt::make_weak(el), key);
}

static void UnhookPopClicks() {
    for (auto const& h : g_popHooked) {
        auto el = h.first.get();
        if (el && g_popHandlerBoxed) {
            try { el.RemoveHandler(UIElement::PointerReleasedEvent(), g_popHandlerBoxed); } catch (...) {}
        }
    }
    g_popHooked.clear();
    g_popHandlerBoxed = nullptr;
    g_popHandler = nullptr;
    g_pops.clear();
}

// Seelen dock wave: item 50, zoom 80, steps 1 / 0.7 / 0.3 of the range.
static constexpr double kItemSize = 50.0;
static constexpr double kItemRange = 30.0;
static winrt::weak_ref<FrameworkElement> g_shelfRef;

static FrameworkElement FindDescendantByClass(FrameworkElement const& root, PCWSTR className) {
    if (!root) return nullptr;
    int c = VisualTreeHelper::GetChildrenCount(root);
    for (int i = 0; i < c; i++) {
        auto ch = VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
        if (!ch) continue;
        if (winrt::get_class_name(ch) == className) return ch;
        auto deep = FindDescendantByClass(ch, className);
        if (deep) return deep;
    }
    return nullptr;
}

static FrameworkElement GetShelf(FrameworkElement const& frame) {
    auto cached = g_shelfRef.get();
    if (cached) return cached;
    // A miss walks the whole taskbar tree: retry at most once a second, not on every frame.
    static std::chrono::steady_clock::time_point s_lastMiss{};
    auto now = std::chrono::steady_clock::now();
    if (s_lastMiss != std::chrono::steady_clock::time_point{} && now - s_lastMiss < std::chrono::seconds(1)) {
        return nullptr;
    }
    auto bg = FindDescendantByClass(frame, L"Taskbar.TaskbarBackground");
    if (!bg || VisualTreeHelper::GetChildrenCount(bg) == 0) {
        s_lastMiss = now;
        return nullptr;
    }
    s_lastMiss = {};
    auto grid = VisualTreeHelper::GetChild(bg, 0).try_as<FrameworkElement>();
    if (grid) g_shelfRef = winrt::make_weak(grid);
    return grid;
}

static void SetShelfGrowth(FrameworkElement const& shelf, double width, double height) {
    if (!shelf) return;
    // Snap each side to whole device pixels so the shelf edges stay crisp while it grows.
    static void* s_shelf = nullptr;
    static double s_scale = 1.0;
    void* key = winrt::get_abi(shelf);
    // Re-read the scale for a new shelf and whenever it returns to rest, so a DPI change is picked up.
    if (key != s_shelf || (width == 0.0 && height == 0.0)) {
        s_scale = 1.0;
        try {
            if (auto root = shelf.XamlRoot()) s_scale = root.RasterizationScale();
        } catch (...) {
        }
        if (!(s_scale > 0.0)) s_scale = 1.0;
    }
    double side = std::round(width / 2.0 * s_scale) / s_scale;
    double top = std::round(height * s_scale) / s_scale;
    static double s_side = -1.0, s_top = -1.0;
    if (key == s_shelf && side == s_side && top == s_top) return;
    s_shelf = key;
    s_side = side; s_top = top;
    Thickness m{};
    m.Left = -side;
    m.Top = -top;
    m.Right = -side;
    m.Bottom = 0.0;
    shelf.Margin(m);
}

// 1.9.5: writes the taskbar's layout (class, name, x, width, visibility) to %TEMP%\dock-layout.txt once per
// load, so a gap or a stray element in the dock can be read instead of guessed.
static void DumpDockLayout(FrameworkElement const& frame) {
    if (!frame) return;
    wchar_t path[MAX_PATH];
    DWORD n = GetTempPathW(MAX_PATH, path);
    if (!n || n > MAX_PATH - 20) return;
    wcscat_s(path, L"dock-layout.txt");
    FILE* f = _wfopen(path, L"w, ccs=UTF-8");
    if (!f) return;
    int lines = 0;
    std::function<void(FrameworkElement const&, int)> walk = [&](FrameworkElement const& e, int depth) {
        if (!e || depth > 14 || lines > 1500) return;
        double x = 0;
        try {
            x = e.TransformToVisual(frame).TransformPoint({0, 0}).X;
        } catch (...) {
        }
        std::wstring name;
        try {
            name = std::wstring(winrt::Windows::UI::Xaml::Automation::AutomationProperties::GetName(e));
        } catch (...) {
        }
        fwprintf(f, L"%*s%s #%s '%s' x=%.1f w=%.1f h=%.1f vis=%d op=%.2f\n", depth * 2, L"",
                 winrt::get_class_name(e).c_str(), e.Name().c_str(), name.substr(0, 60).c_str(), x,
                 e.ActualWidth(), e.ActualHeight(), e.Visibility() == Visibility::Visible ? 1 : 0,
                 e.Opacity());
        lines++;
        int c = VisualTreeHelper::GetChildrenCount(e);
        for (int i = 0; i < c; i++) {
            auto ch = VisualTreeHelper::GetChild(e, i).try_as<FrameworkElement>();
            if (ch) walk(ch, depth + 1);
        }
    };
    try {
        walk(frame, 0);
    } catch (...) {
    }
    fclose(f);
}

// 1.9.6: the taskbar can keep a button it no longer shows (a console window handed off to Windows Terminal
// leaves a "Windows PowerShell" button): it parks the button off-screen at x = -10000 but its layout still
// keeps the button's slot, which shows as an empty space at the dock's right end. The slot can't be removed
// (the layout ignores the button's own width), so while a parked button exists the button row gets a negative
// right margin of exactly the empty space between its last shown button and its end; the dock shrinks to fit.
static winrt::weak_ref<FrameworkElement> g_parkRow, g_parkFrame;
static winrt::event_token g_parkToken{};
static bool g_parkBusy = false, g_parkMarginSet = false, g_parkDump = false;
static Thickness g_parkOrigMargin{};
static void DumpDockLayout(FrameworkElement const& frame);

static void FixParkedButtons() {
    if (g_parkBusy || g_unloading) return;
    auto row = g_parkRow.get();
    if (!row) return;
    g_parkBusy = true;
    try {
        if (g_parkDump) {
            // The layout after the last change, for checking.
            g_parkDump = false;
            DumpDockLayout(g_parkFrame.get());
        }
        int c = VisualTreeHelper::GetChildrenCount(row);
        bool parked = false;
        double lastRight = 0, extX = -1;
        for (int i = 0; i < c; i++) {
            auto ch = VisualTreeHelper::GetChild(row, i).try_as<FrameworkElement>();
            if (!ch) continue;
            auto cls = winrt::get_class_name(ch);
            double x = ch.TransformToVisual(row).TransformPoint({0, 0}).X;
            if (cls == L"Taskbar.TaskbarExtensionElement") {
                extX = x;
            } else if (x < -5000.0) {
                if (cls == L"Taskbar.TaskListButton") parked = true;
            } else if (ch.Visibility() == Visibility::Visible && ch.ActualWidth() > 0) {
                lastRight = std::max(lastRight, x + ch.ActualWidth());
            }
        }
        double gap = parked && extX > 0 ? std::round(extX - lastRight) : 0.0;
        if (gap < 2.0) gap = 0.0;
        if (gap > 0.0) {
            Thickness m = g_parkMarginSet ? row.Margin() : (g_parkOrigMargin = row.Margin());
            double want = g_parkOrigMargin.Right - gap;
            if (!g_parkMarginSet || std::abs(m.Right - want) > 0.5) {
                m = g_parkOrigMargin;
                m.Right = want;
                row.Margin(m);
                g_parkMarginSet = true;
                g_parkDump = true;
                Wh_Log(L"DockAnimation: parked taskbar button: row margin -%.1f", gap);
            }
        } else if (g_parkMarginSet && !parked) {
            row.Margin(g_parkOrigMargin);
            g_parkMarginSet = false;
            g_parkDump = true;
        }
    } catch (...) {
    }
    g_parkBusy = false;
}

static void WatchParkedButtons(FrameworkElement const& frame) {
    if (!frame || g_unloading) return;
    if (g_parkRow.get()) return;
    auto row = FindNamedDescendant(frame, L"TaskbarFrameRepeater");
    if (!row) return;
    g_parkRow = winrt::make_weak(row);
    g_parkFrame = winrt::make_weak(frame);
    g_parkMarginSet = false;
    g_parkToken = row.LayoutUpdated([](auto const&, auto const&) { FixParkedButtons(); });
    FixParkedButtons();
}

static void UnwatchParkedButtons() {
    if (auto row = g_parkRow.get()) {
        try {
            row.LayoutUpdated(g_parkToken);
            if (g_parkMarginSet) row.Margin(g_parkOrigMargin);
        } catch (...) {
        }
    }
    g_parkMarginSet = false;
    g_parkRow = nullptr;
    g_parkFrame = nullptr;
}

// 1.9.7: keep the hidden system tray out of the dock. The tray is hidden by windows-11-taskbar-styler rules
// (Width 0, MaxWidth 0, Opacity 0, no hit testing on SystemTrayFrame; Opacity 0 and no hit testing on
// SystemTrayFrameGrid). At logon those rules sometimes do not stick, the invisible tray keeps its width and the
// dock's shelf extends over it as an empty black block. The dock now asserts the same values itself.
// Event driven, nothing polls: handlers are registered once per element (Loaded, Unloaded, SizeChanged and a
// change callback for each hidden property) and a value is only written when it differs. The tray is never set
// to Visibility=Collapsed (that caused Explorer crash loops).
static winrt::weak_ref<FrameworkElement> g_trayFrameRef, g_trayGridRef, g_trayRepeaterRef;
static winrt::event_token g_trayFrameLoadedTok{}, g_trayFrameUnloadedTok{}, g_trayFrameSizeTok{};
static winrt::event_token g_trayGridLoadedTok{}, g_trayGridSizeTok{}, g_trayRepeaterSizeTok{};
static int64_t g_trayFrameProps[4]{}, g_trayGridProps[2]{};
static bool g_trayGridAttached = false;
static std::atomic<bool> g_trayAttached = false;
static bool g_trayBusy = false;
static int g_trayBurst = 0;
static std::chrono::steady_clock::time_point g_trayBurstStart{};

static void EnforceTray() {
    if (g_unloading || g_trayBusy) return;
    // Safety net: if something else keeps undoing the hide, give up for the second instead of fighting it.
    auto now = std::chrono::steady_clock::now();
    if (now - g_trayBurstStart > std::chrono::seconds(1)) {
        g_trayBurstStart = now;
        g_trayBurst = 0;
    }
    if (++g_trayBurst > 60) return;
    g_trayBusy = true;
    try {
        if (auto f = g_trayFrameRef.get()) {
            if (f.Width() != 0.0) f.Width(0.0);
            if (f.MaxWidth() != 0.0) f.MaxWidth(0.0);
            if (f.Opacity() != 0.0) f.Opacity(0.0);
            if (f.IsHitTestVisible()) f.IsHitTestVisible(false);
        }
        if (auto g = g_trayGridRef.get()) {
            if (g.Opacity() != 0.0) g.Opacity(0.0);
            if (g.IsHitTestVisible()) g.IsHitTestVisible(false);
        }
    } catch (...) {
    }
    g_trayBusy = false;
}

static void TrayAttachGrid(FrameworkElement const& frame) {
    if (g_trayGridAttached || g_unloading) return;
    auto grid = FindNamedDescendant(frame, L"SystemTrayFrameGrid");
    if (!grid) return;
    g_trayGridRef = winrt::make_weak(grid);
    g_trayGridLoadedTok = grid.Loaded([](auto const&, auto const&) {
        g_trayBurst = 0;
        EnforceTray();
    });
    g_trayGridSizeTok = grid.SizeChanged([](auto const&, auto const&) { EnforceTray(); });
    DependencyProperty gp[2] = {UIElement::OpacityProperty(), UIElement::IsHitTestVisibleProperty()};
    for (int i = 0; i < 2; i++) {
        g_trayGridProps[i] = grid.RegisterPropertyChangedCallback(gp[i], [](auto const&, auto const&) { EnforceTray(); });
    }
    g_trayGridAttached = true;
}

static void TrayDetach() {
    if (auto f = g_trayFrameRef.get()) {
        try {
            if (g_trayFrameLoadedTok) f.Loaded(g_trayFrameLoadedTok);
            if (g_trayFrameUnloadedTok) f.Unloaded(g_trayFrameUnloadedTok);
            if (g_trayFrameSizeTok) f.SizeChanged(g_trayFrameSizeTok);
            DependencyProperty fp[4] = {FrameworkElement::WidthProperty(), FrameworkElement::MaxWidthProperty(),
                                        UIElement::OpacityProperty(), UIElement::IsHitTestVisibleProperty()};
            for (int i = 0; i < 4; i++) {
                if (g_trayFrameProps[i]) f.UnregisterPropertyChangedCallback(fp[i], g_trayFrameProps[i]);
            }
        } catch (...) {
        }
    }
    if (auto g = g_trayGridRef.get()) {
        try {
            if (g_trayGridLoadedTok) g.Loaded(g_trayGridLoadedTok);
            if (g_trayGridSizeTok) g.SizeChanged(g_trayGridSizeTok);
            DependencyProperty gp[2] = {UIElement::OpacityProperty(), UIElement::IsHitTestVisibleProperty()};
            for (int i = 0; i < 2; i++) {
                if (g_trayGridProps[i]) g.UnregisterPropertyChangedCallback(gp[i], g_trayGridProps[i]);
            }
        } catch (...) {
        }
    }
    g_trayFrameLoadedTok = g_trayFrameUnloadedTok = g_trayFrameSizeTok = {};
    g_trayGridLoadedTok = g_trayGridSizeTok = {};
    for (auto& t : g_trayFrameProps) t = 0;
    for (auto& t : g_trayGridProps) t = 0;
    g_trayFrameRef = nullptr;
    g_trayGridRef = nullptr;
    g_trayGridAttached = false;
    g_trayAttached = false;
}

// Looks for the tray among the taskbar row's realized children (shallow, no tree walk) and attaches once.
static void TrayScan(FrameworkElement const& repeater) {
    if (g_unloading || g_trayAttached.load() || !repeater) return;
    FrameworkElement tray{nullptr};
    int c = VisualTreeHelper::GetChildrenCount(repeater);
    for (int i = 0; i < c && !tray; i++) {
        auto ch = VisualTreeHelper::GetChild(repeater, i).try_as<FrameworkElement>();
        if (!ch || winrt::get_class_name(ch) != L"Taskbar.TaskbarExtensionElement") continue;
        tray = FindDescendantByClass(ch, L"SystemTray.SystemTrayFrame");
    }
    if (!tray) return;
    TrayDetach();
    g_trayFrameRef = winrt::make_weak(tray);
    g_trayFrameLoadedTok = tray.Loaded([](auto const& s, auto const&) {
        g_trayBurst = 0;
        if (auto f = s.template try_as<FrameworkElement>()) TrayAttachGrid(f);
        EnforceTray();
    });
    g_trayFrameUnloadedTok = tray.Unloaded([](auto const&, auto const&) {
        // Gone from the tree: let the next layout look for the tray again.
        g_trayAttached = false;
    });
    g_trayFrameSizeTok = tray.SizeChanged([](auto const& s, auto const&) {
        if (auto f = s.template try_as<FrameworkElement>()) TrayAttachGrid(f);
        EnforceTray();
    });
    DependencyProperty fp[4] = {FrameworkElement::WidthProperty(), FrameworkElement::MaxWidthProperty(),
                                UIElement::OpacityProperty(), UIElement::IsHitTestVisibleProperty()};
    for (int i = 0; i < 4; i++) {
        g_trayFrameProps[i] = tray.RegisterPropertyChangedCallback(fp[i], [](auto const&, auto const&) { EnforceTray(); });
    }
    g_trayAttached = true;
    TrayAttachGrid(tray);
    g_trayBurst = 0;
    EnforceTray();
    Wh_Log(L"DockAnimation: tray hide enforced (w=%.1f)", tray.ActualWidth());
}

// Called on every taskbar layout pass and pointer move; once the tray is attached this is one atomic read.
static void TrayEnsure(FrameworkElement const& taskbarFrame) {
    if (g_unloading || g_trayAttached.load() || !taskbarFrame) return;
    try {
        auto repeater = g_trayRepeaterRef.get();
        if (!repeater) {
            repeater = FindNamedDescendant(taskbarFrame, L"TaskbarFrameRepeater");
            if (!repeater) return;
            g_trayRepeaterRef = winrt::make_weak(repeater);
            // The row is resized when the tray or a button is realized or changes: look again then.
            g_trayRepeaterSizeTok = repeater.SizeChanged([](auto const& s, auto const&) {
                if (auto r = s.template try_as<FrameworkElement>()) {
                    try {
                        TrayScan(r);
                    } catch (...) {
                    }
                }
            });
        }
        TrayScan(repeater);
    } catch (...) {
    }
}

static void TrayUnwatch() {
    try {
        TrayDetach();
        if (auto r = g_trayRepeaterRef.get()) {
            if (g_trayRepeaterSizeTok) r.SizeChanged(g_trayRepeaterSizeTok);
        }
    } catch (...) {
    }
    g_trayRepeaterSizeTok = {};
    g_trayRepeaterRef = nullptr;
}

void ApplyAnimation(double mouseX, DockAnimationContext& ctx, double intensity, double dtSec) {
    const size_t n = ctx.icons.size();
    std::vector<double> scales(n, 1.0);
    auto taskbarFrame = ctx.taskbarFrame.get();
    if (!taskbarFrame) {
        // Taskbar recreated: nothing to move, so let the frame clock stop.
        g_dockSettled = true;
        return;
    }

    // Where the pointer sits along the row of icons, as a fractional icon index.
    double hoverPos = 0.0;
    {
        auto visual = [&](size_t k) { return ctx.icons[k].originalCenterX + ctx.icons[k].state.waveTranslateX; };
        if (n > 0) {
            if (mouseX <= visual(0)) {
                hoverPos = 0.0;
            } else if (mouseX >= visual(n - 1)) {
                hoverPos = (double)(n - 1);
            } else {
                for (size_t k = 0; k + 1 < n; k++) {
                    double a = visual(k), b = visual(k + 1);
                    if (mouseX >= a && mouseX <= b) {
                        hoverPos = (double)k + (b > a ? (mouseX - a) / (b - a) : 0.0);
                        break;
                    }
                }
            }
        }
    }
    // Fade the wave out as the pointer moves off either end of the dock (smoothstep, no corner).
    double offDock = 0.0;
    if (n > 0) {
        double first = ctx.icons.front().originalCenterX + ctx.icons.front().state.waveTranslateX;
        double last = ctx.icons.back().originalCenterX + ctx.icons.back().state.waveTranslateX;
        if (mouseX < first) offDock = first - mouseX;
        else if (mouseX > last) offDock = mouseX - last;
    }
    double fadeT = std::clamp((offDock - 40.0) / 40.0, 0.0, 1.0);
    const double dockFade = 1.0 - fadeT * fadeT * (3.0 - 2.0 * fadeT);

    // Seelen steps 1 / 0.7 / 0.3 / 0 at whole icon distances, joined by a smooth (C1) Hermite curve so the
    // sizes have no kinks as the pointer crosses an icon centre or edge.
    static constexpr double kVals[4] = {1.0, 0.7, 0.3, 0.0};
    static constexpr double kSlopes[4] = {0.0, -0.35, -0.35, 0.0};
    for (size_t i = 0; i < n; i++) {
        double d = std::abs((double)i - hoverPos);
        double m = 0.0;
        if (d < 3.0) {
            int k = std::min(2, (int)d);
            double t = d - k, t2 = t * t, t3 = t2 * t;
            m = (2 * t3 - 3 * t2 + 1) * kVals[k] + (t3 - 2 * t2 + t) * kSlopes[k] +
                (-2 * t3 + 3 * t2) * kVals[k + 1] + (t3 - t2) * kSlopes[k + 1];
            m = std::clamp(m, 0.0, 1.0);
        }
        m *= dockFade;
        scales[i] = (kItemSize + kItemRange * m) / kItemSize;
    }

    // QUICK spring per icon, integrated on real elapsed time (clamped), retargeting from the current
    // size and velocity whenever the target moves.
    const double frameStep = std::clamp(dtSec, 0.0, kMaxFrameDt);
    constexpr int kSubSteps = 4;
    const double h = frameStep / kSubSteps;
    double drawnTotal = 0.0;
    bool settled = true;
    for (size_t i = 0; i < n; i++) {
        auto& st = ctx.icons[i].state;
        double target = 1.0 + (scales[i] - 1.0) * intensity;
        double x = st.waveScale, v = st.waveVel;
        for (int sub = 0; sub < kSubSteps; sub++) {
            v += (kQuickK * (target - x) - kQuickC * v) * h;
            x += v * h;
        }
        if (std::abs(target - x) * kItemSize < kSettlePx && std::abs(v) * kItemSize < kSettleVelPx) {
            x = target;
            v = 0.0;
        } else {
            settled = false;
        }
        st.waveScale = x;
        st.waveVel = v;
        drawnTotal += std::max(0.0, x - 1.0) * kItemSize;
    }

    // Hop offsets of the icons that were clicked; finished hops are dropped.
    struct PopNow { void* key; double y; };
    PopNow popNow[8];
    size_t popCount = 0;
    if (!g_pops.empty()) {
        auto now = std::chrono::steady_clock::now();
        for (auto it = g_pops.begin(); it != g_pops.end();) {
            const double hopSec = it->hops > 1 ? 0.36 : 0.26;
            double t = std::chrono::duration<double>(now - it->start).count();
            if (t >= hopSec * it->hops || !it->element.get()) {
                it = g_pops.erase(it);
                continue;
            }
            int hop = (int)(t / hopSec);
            double phase = (t - hop * hopSec) / hopSec;
            if (popCount < 8) {
                popNow[popCount++] = {it->key, -it->height * std::pow(0.58, hop) * std::sin(phase * 3.14159265)};
            }
            ++it;
        }
    }

    double drawnSoFar = 0.0;
    for (size_t i = 0; i < n; i++) {
        auto& st = ctx.icons[i].state;
        double extra = std::max(0.0, st.waveScale - 1.0) * kItemSize;
        st.waveTranslateX = drawnSoFar + extra / 2.0 - drawnTotal / 2.0;
        drawnSoFar += extra;

        auto element = ctx.icons[i].element.get();
        if (!element) continue;
        void* key = winrt::get_abi(element);
        double wantPopY = 0.0;
        for (size_t p = 0; p < popCount; p++) {
            if (popNow[p].key == key) { wantPopY = popNow[p].y; break; }
        }
        if (std::abs(st.waveScale - st.appliedScale) < 0.0005 &&
            std::abs(st.waveTranslateX - st.appliedX) < 0.05 &&
            std::abs(wantPopY - st.appliedPopY) < 0.05) {
            continue;
        }

        auto tg = element.RenderTransform().try_as<TransformGroup>();
        if (!tg || tg.Children().Size() < 4) continue;
        auto waveScale = tg.Children().GetAt(0).try_as<ScaleTransform>();
        auto waveTranslate = tg.Children().GetAt(1).try_as<TranslateTransform>();
        auto bounceTranslate = tg.Children().GetAt(3).try_as<TranslateTransform>();
        if (!waveScale || !waveTranslate || !bounceTranslate) continue;

        waveScale.ScaleX(st.waveScale);
        waveScale.ScaleY(st.waveScale);
        waveTranslate.X(st.waveTranslateX);
        bounceTranslate.Y(wantPopY);
        st.appliedScale = st.waveScale;
        st.appliedX = st.waveTranslateX;
        st.appliedPopY = wantPopY;
    }
    g_dockSettled = settled && g_pops.empty();

    try {
        SetShelfGrowth(GetShelf(taskbarFrame), drawnTotal, 0.0);
    } catch (...) {
    }
}

void ResetAllIconScales(std::vector<TaskbarIconInfo>& icons) {
    try { SetShelfGrowth(g_shelfRef.get(), 0.0, 0.0); } catch (...) {}
    if (icons.empty()) return;
    try {
        for (auto& iconInfo : icons) {
            auto element = iconInfo.element.get();
            if (!element) continue;
            auto tg = element.RenderTransform().try_as<TransformGroup>();
            if (!tg || tg.Children().Size() < 4) continue;
            auto waveScale = tg.Children().GetAt(0).try_as<ScaleTransform>();
            auto waveTranslate = tg.Children().GetAt(1).try_as<TranslateTransform>();
            auto bounceScale = tg.Children().GetAt(2).try_as<ScaleTransform>();
            auto bounceTranslate = tg.Children().GetAt(3).try_as<TranslateTransform>();

            if (waveScale) {
                waveScale.ScaleX(1.0);
                waveScale.ScaleY(1.0);
            }
            if (waveTranslate) {
                waveTranslate.X(0.0);
            }
            if (bounceScale) {
                bounceScale.ScaleX(1.0);
                bounceScale.ScaleY(1.0);
            }
            if (bounceTranslate) {
                bounceTranslate.Y(0.0);
            }
        }
    } catch (winrt::hresult_error const& e) {
        Wh_Log(L"DockAnimation: HRESULT error in ResetAllIconScales: %s", e.message().c_str());
    }
}

// Event handlers
void OnTaskbarPointerMoved(void* pThis_key, Input::PointerRoutedEventArgs const& args) {
    try {
        auto it = g_contexts.find(pThis_key);
        if (it == g_contexts.end()) return;
        auto& ctx = it->second;
        auto frame = ctx.taskbarFrame.get();
        if (!frame) return;       
        // Re-entering while the exit is still shrinking the icons: resume at full intensity so the spring
        // retargets from the current sizes, instead of restarting the entry ramp from 0 (which dipped further).
        if (!g_isMouseInside && g_isRenderingHooked && !g_dockSettled && g_animationIntensity.load() <= 0.0) {
            g_animationIntensity = 1.0;
        }
        g_isMouseInside = true;
        g_activeContextKey = pThis_key;
        double mouseX = args.GetCurrentPoint(frame).Position().X;
        if (std::abs(mouseX - g_lastMouseX.load()) > MOUSE_STOP_THRESHOLD) {
            g_lastSignificantMoveTime = std::chrono::steady_clock::now();
        }
        g_lastMouseX = mouseX;
        if (!g_unloading && !g_isRenderingHooked.exchange(true)) {
            g_lastRenderTime = std::chrono::steady_clock::now();
            g_renderingToken = Media::CompositionTarget::Rendering(OnCompositionTargetRendering);
            g_lastSignificantMoveTime = std::chrono::steady_clock::now();
        }
    } catch (winrt::hresult_error const& e) {
        Wh_Log(L"DockAnimation: HRESULT Error in OnTaskbarPointerMoved: %s", e.message().c_str());
    }
}

void OnTaskbarPointerExited(void* pThis_key) {
    try {
        if (g_activeContextKey.load() == pThis_key) {
            g_isMouseInside = false;
            g_isBouncing = false;
            WakeRenderLoop();
        }
    } catch (winrt::hresult_error const& e) {
        Wh_Log(L"DockAnimation: HRESULT Error in OnTaskbarPointerExited: %s", e.message().c_str());
    }
}

FrameworkElement FindChildByClassNamePartial(FrameworkElement element, PCWSTR partialName) {
    if (!element) return nullptr;
    return EnumChildElements(element, [partialName](FrameworkElement child) {
        auto className = winrt::get_class_name(child);
        return std::wstring_view(className).find(partialName) != std::wstring_view::npos;
    });
}

static FrameworkElement FindIconHost(FrameworkElement const& taskbarFrame) {
    FrameworkElement host = FindChildByClassNamePartial(taskbarFrame, L"TaskbarFrameRepeater");
    if (!host) host = FindChildByClassName(taskbarFrame, L"TaskbarFrameRepeater");
    if (!host) host = FindChildByClassName(taskbarFrame, L"TaskbarItemHost");
    return host;
}

static uint64_t Fnv1aMix(uint64_t h, uint64_t v) {
    h ^= v;
    h *= 1099511628211ULL;
    return h;
}

static HostSignature ComputeHostSignature(FrameworkElement const& host) {
    HostSignature sig;
    sig.count = VisualTreeHelper::GetChildrenCount(host);
    sig.width = host.ActualWidth();

    uint64_t h = 1469598103934665603ULL;
    for (int i = 0; i < sig.count; i++) {
        auto child = VisualTreeHelper::GetChild(host, i).try_as<FrameworkElement>();
        if (!child) continue;
        h = Fnv1aMix(h, (uint64_t)winrt::get_abi(child));
        h = Fnv1aMix(h, (uint64_t)(child.ActualWidth() * 10.0));
    }
    sig.orderHash = h;
    return sig;
}

static bool SigDifferent(HostSignature const& a, HostSignature const& b) {
    if (a.count != b.count) return true;
    if (std::abs(a.width - b.width) > 0.5) return true;
    if (a.orderHash != b.orderHash) return true;
    return false;
}

enum class ButtonKind {
    App,
    Start,
    Search,
    TaskView,
    Widgets,
    Weather,
    SystemOther
};

static std::wstring W(winrt::hstring const& s) {
    return std::wstring(s.c_str());
}

static std::wstring ToLower(std::wstring s) {
    for (auto& ch : s) ch = (wchar_t)towlower(ch);
    return s;
}

static ButtonKind ClassifyButton(FrameworkElement const& e) {
    if (!e) return ButtonKind::SystemOther;

    std::wstring cn     = W(winrt::get_class_name(e));
    std::wstring feName = W(e.Name());
    std::wstring aid    = W(AutomationProperties::GetAutomationId(e));
    std::wstring nm     = W(AutomationProperties::GetName(e));

    std::wstring hay = ToLower(cn + L"|" + feName + L"|" + aid + L"|" + nm);

    auto has = [&](std::wstring_view s) {
        return hay.find(std::wstring(s)) != std::wstring::npos;
    };

    if (has(L"startbutton") || has(L"start")) return ButtonKind::Start;
    if (has(L"searchbutton") || has(L"search")) return ButtonKind::Search;
    if (has(L"taskviewbutton") || has(L"task view") || has(L"taskview")) return ButtonKind::TaskView;
    if (has(L"widgetsbutton") || has(L"widgets")) return ButtonKind::Widgets;
    if (has(L"weather")) return ButtonKind::Weather;

    if (has(L"appid:")) return ButtonKind::App;

    {
        std::wstring cnL = ToLower(cn);
        if (cnL == L"taskbar.tasklistbutton" ||
            (cnL.size() >= 13 && cnL.rfind(L".tasklistbutton") == cnL.size() - 13)) {
            return ButtonKind::App;
        }
    }

    return ButtonKind::SystemOther;
}


static bool ShouldAnimateElement(FrameworkElement const& e) {
    const int mode = g_settings.excludeSystemButtonsMode;
    if (mode == 0) return true;

    ButtonKind k = ClassifyButton(e);

    if (mode == 3) return k == ButtonKind::App;
    if (mode == 2) return k == ButtonKind::App;
    if (mode == 1) return k != ButtonKind::Start;

    return true;
}

static void ResetElementTransforms(FrameworkElement const& element) {
    auto tg = element.RenderTransform().try_as<TransformGroup>();
    if (!tg || tg.Children().Size() < 4) return;

    auto waveScale = tg.Children().GetAt(0).try_as<ScaleTransform>();
    auto waveTranslate = tg.Children().GetAt(1).try_as<TranslateTransform>();
    auto bounceScale = tg.Children().GetAt(2).try_as<ScaleTransform>();
    auto bounceTranslate = tg.Children().GetAt(3).try_as<TranslateTransform>();

    if (waveScale) { waveScale.ScaleX(1.0); waveScale.ScaleY(1.0); }
    if (waveTranslate) { waveTranslate.X(0.0); }
    if (bounceScale) { bounceScale.ScaleX(1.0); bounceScale.ScaleY(1.0); }
    if (bounceTranslate) { bounceTranslate.Y(0.0); }
}

static bool RebaseIconGeometryFast(DockAnimationContext& ctx) {
    auto frame = ctx.taskbarFrame.get();
    if (!frame) return false;

    bool changed = false;

    for (auto it = ctx.icons.begin(); it != ctx.icons.end(); ) {
        if (!it->element.get()) {
            it = ctx.icons.erase(it);
            changed = true;
        } else {
            ++it;
        }
    }

    for (auto& info : ctx.icons) {
        auto e = info.element.get();
        if (!e) continue;

        try {
            double oldX = info.originalCenterX;
            double oldW = info.elementWidth;

            auto t = e.TransformToVisual(frame);
            double w = e.ActualWidth();
            auto pt = t.TransformPoint({(float)(w / 2.0), 0});
            info.elementWidth = w;

            float yOrigin = g_settings.disableVerticalBounce
                ? 0.5f
                : (g_settings.mirrorAnimation ? 0.0f : 1.0f);

            if (g_settings.taskbarLabelsMode) {
                double newStartX = pt.X;
                info.originalCenterX = newStartX;

                float iconCenterPx = 24.0f;
                float iconCenterProportion = (w > 0.0) ? (iconCenterPx / (float)w) : 0.5f;
                e.RenderTransformOrigin({ iconCenterProportion, yOrigin });

                if (std::abs(newStartX - oldX) > 0.5) changed = true;
            } else {
                double newCenterX = pt.X - info.state.waveTranslateX;
                info.originalCenterX = newCenterX;

                e.RenderTransformOrigin({ 0.5f, yOrigin });

                if (std::abs(newCenterX - oldX) > 0.5) changed = true;
            }

            if (std::abs(w - oldW) > 0.5) changed = true;
        } catch (...) {
        }
    }

    if (changed && ctx.icons.size() > 1) {
        std::sort(ctx.icons.begin(), ctx.icons.end(),
            [](TaskbarIconInfo const& a, TaskbarIconInfo const& b) {
                return a.originalCenterX < b.originalCenterX;
            });
    }

    return changed;
}

// Builds or refreshes the icon list and sets up transforms for animation (scale + translate).
void RefreshIconPositions(DockAnimationContext& ctx) {
    // preserve state
    std::unordered_map<void*, IconAnimState> prevStates;
    std::unordered_set<void*> prevElements;

    for (auto& old : ctx.icons) {
        if (auto e = old.element.get()) {
            void* key = winrt::get_abi(e);
            prevStates[key] = old.state;
            prevElements.insert(key);
        }
    }

    std::vector<TaskbarIconInfo> newIcons;

    auto taskbarFrame = ctx.taskbarFrame.get();
    if (!taskbarFrame) return;
    WatchParkedButtons(taskbarFrame);

    auto IsTaskListButtonExact = [&](FrameworkElement const& e) -> bool {
        if (!e) return false;
        return winrt::get_class_name(e) == L"Taskbar.TaskListButton";
    };

    auto IsTaskListButtonPanel = [&](FrameworkElement const& e) -> bool {
        if (!e) return false;
        return winrt::get_class_name(e) == L"Taskbar.TaskListButtonPanel";
    };

    std::function<FrameworkElement(FrameworkElement)> FindFirstTaskListButton =
        [&](FrameworkElement root) -> FrameworkElement {
            if (!root) return nullptr;
            if (IsTaskListButtonExact(root)) return root;

            int c = VisualTreeHelper::GetChildrenCount(root);
            for (int i = 0; i < c; i++) {
                auto ch = VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
                if (!ch) continue;
                if (IsTaskListButtonExact(ch)) return ch;
                auto deep = FindFirstTaskListButton(ch);
                if (deep) return deep;
            }
            return nullptr;
        };

    // classifier node
    std::function<FrameworkElement(FrameworkElement)> FindClassifierNode =
        [&](FrameworkElement root) -> FrameworkElement {
            if (!root) return nullptr;

            auto aid = W(AutomationProperties::GetAutomationId(root));
            auto nm  = W(AutomationProperties::GetName(root));
            if (!aid.empty() || !nm.empty()) return root;

            int c = VisualTreeHelper::GetChildrenCount(root);
            for (int i = 0; i < c; i++) {
                auto ch = VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
                if (!ch) continue;
                auto hit = FindClassifierNode(ch);
                if (hit) return hit;
            }
            return nullptr;
        };

    // candidate in fallback: TaskListButton + TaskListButtonPanel
    auto IsFallbackCandidate = [&](FrameworkElement const& e) -> bool {
        if (!e) return false;

        if (IsTaskListButtonExact(e) || IsTaskListButtonPanel(e)) return true;

        auto cn = winrt::get_class_name(e);
        if (std::wstring_view(cn).find(L"Taskbar.") != std::wstring_view::npos) {
            auto aid = W(AutomationProperties::GetAutomationId(e));
            auto nm  = W(AutomationProperties::GetName(e));
            if (!aid.empty() || !nm.empty()) return true;
        }

        return false;
    };

    // Setup & add element (transform + icon geometry)
    auto SetupAndAddElement = [&](FrameworkElement const& element) {
        try {
            if (!element) return;

            auto tg = element.RenderTransform().try_as<TransformGroup>();
            if (!tg || tg.Children().Size() < 4) {
                tg = TransformGroup();
                tg.Children().Append(ScaleTransform());       // 0 waveScale
                tg.Children().Append(TranslateTransform());   // 1 waveTranslate
                tg.Children().Append(ScaleTransform());       // 2 bounceScale
                tg.Children().Append(TranslateTransform());   // 3 bounceTranslate
                element.RenderTransform(tg);
            }

            float yOrigin = g_settings.disableVerticalBounce
                ? 0.5f
                : (g_settings.mirrorAnimation ? 0.0f : 1.0f);

            auto transform = element.TransformToVisual(taskbarFrame);
            auto point = transform.TransformPoint({0, 0});

            TaskbarIconInfo info;
            info.element = element;
            info.elementWidth = element.ActualWidth();

            if (g_settings.taskbarLabelsMode) {
                float iconCenterPx = 24.0f;
                float iconCenterProportion =
                    (info.elementWidth > 0) ? (iconCenterPx / (float)info.elementWidth) : 0.5f;

                element.RenderTransformOrigin({ iconCenterProportion, yOrigin });
                info.originalCenterX = point.X;
            } else {
                element.RenderTransformOrigin({ 0.5f, yOrigin });
                info.originalCenterX = transform.TransformPoint({(float)(info.elementWidth / 2.0), 0}).X;
            }

            void* key = winrt::get_abi(element);

            auto it = prevStates.find(key);
            if (it != prevStates.end()) {
                info.state = it->second;
                if (!g_settings.taskbarLabelsMode) info.originalCenterX -= info.state.waveTranslateX;

                auto waveScale = tg.Children().GetAt(0).try_as<ScaleTransform>();
                auto waveTranslate = tg.Children().GetAt(1).try_as<TranslateTransform>();
                if (waveScale) {
                    waveScale.ScaleX(info.state.waveScale);
                    waveScale.ScaleY(info.state.waveScale);
                }
                if (waveTranslate) {
                    waveTranslate.X(info.state.waveTranslateX);
                }
            }

            HookPopClick(element);
            newIcons.push_back(info);
        } catch (winrt::hresult_error const& e) {
            Wh_Log(L"DockAnimation: HRESULT error in SetupAndAddElement: %s", e.message().c_str());
        }
    };

    // SMART host find (structure-based)
    auto FindSmartHost = [&]() -> FrameworkElement {
        std::vector<FrameworkElement> nodes;
        nodes.reserve(512);

        std::vector<FrameworkElement> stack;
        stack.reserve(512);
        stack.push_back(taskbarFrame);

        while (!stack.empty()) {
            auto cur = stack.back();
            stack.pop_back();
            if (!cur) continue;

            nodes.push_back(cur);

            int c = VisualTreeHelper::GetChildrenCount(cur);
            for (int i = 0; i < c; i++) {
                auto ch = VisualTreeHelper::GetChild(cur, i).try_as<FrameworkElement>();
                if (ch) stack.push_back(ch);
            }
        }

        std::function<bool(FrameworkElement,int)> SubtreeHasIconLike =
            [&](FrameworkElement root, int depth) -> bool {
                if (!root || depth <= 0) return false;
                if (IsTaskListButtonExact(root) || IsTaskListButtonPanel(root)) return true;

                int c = VisualTreeHelper::GetChildrenCount(root);
                for (int i = 0; i < c; i++) {
                    auto ch = VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
                    if (!ch) continue;
                    if (SubtreeHasIconLike(ch, depth - 1)) return true;
                }
                return false;
            };

        FrameworkElement best = nullptr;
        int bestHits = 0;
        double bestWidth = 0.0;

        for (auto const& n : nodes) {
            int c = VisualTreeHelper::GetChildrenCount(n);
            if (c < 3 || c > 120) continue;

            int hits = 0;
            for (int i = 0; i < c; i++) {
                auto ch = VisualTreeHelper::GetChild(n, i).try_as<FrameworkElement>();
                if (!ch) continue;
                if (SubtreeHasIconLike(ch, 5)) hits++;
            }

            if (hits >= 3) {
                double w = (double)n.ActualWidth();
                if (hits > bestHits || (hits == bestHits && w > bestWidth)) {
                    best = n;
                    bestHits = hits;
                    bestWidth = w;
                }
            }
        }

        return best;
    };

    // host selection
    auto host = ctx.iconHost.get();
    if (!host) {
        host = FindSmartHost();
        if (host) {
            ctx.iconHost = host;
            DumpDockLayout(taskbarFrame);
        }
    }

    try {
        if (host) {
            // MAIN: enumerate host children
            int count = VisualTreeHelper::GetChildrenCount(host);
            for (int i = 0; i < count; i++) {
                auto child = VisualTreeHelper::GetChild(host, i).try_as<FrameworkElement>();
                if (!child) continue;

                FrameworkElement classifier = FindClassifierNode(child);
                FrameworkElement base = classifier ? classifier : child;

                bool animate = (g_settings.excludeSystemButtonsMode == 0)
                    ? true
                    : ShouldAnimateElement(base);

                // target: prefer TaskListButton inside, else child
                FrameworkElement target = FindFirstTaskListButton(child);
                if (!target) target = child;

                if (!animate) {
                    void* kT = winrt::get_abi(target);
                    if (prevElements.contains(kT)) ResetElementTransforms(target);

                    void* kC = winrt::get_abi(child);
                    if (prevElements.contains(kC)) ResetElementTransforms(child);
                    continue;
                }

                SetupAndAddElement(target);
            }

            ctx.lastSig = ComputeHostSignature(host);
        } else {
            // FALLBACK: recurse and include TaskListButtonPanel too
            std::function<void(FrameworkElement)> recurse = [&](FrameworkElement element) {
                if (!element) return;

                if (IsFallbackCandidate(element)) {
                    FrameworkElement classifier = FindClassifierNode(element);
                    FrameworkElement base = classifier ? classifier : element;

                    bool animate = (g_settings.excludeSystemButtonsMode == 0)
                        ? true
                        : ShouldAnimateElement(base);

                    FrameworkElement target = FindFirstTaskListButton(element);
                    if (!target) target = element;

                    if (!animate) {
                        void* k = winrt::get_abi(target);
                        if (prevElements.contains(k)) ResetElementTransforms(target);
                    } else {
                        SetupAndAddElement(target);
                    }
                }

                int c = VisualTreeHelper::GetChildrenCount(element);
                for (int i = 0; i < c; i++) {
                    auto ch = VisualTreeHelper::GetChild(element, i).try_as<FrameworkElement>();
                    if (ch) recurse(ch);
                }
            };

            recurse(taskbarFrame);
        }

        std::sort(newIcons.begin(), newIcons.end(),
            [](TaskbarIconInfo const& a, TaskbarIconInfo const& b) {
                return a.originalCenterX < b.originalCenterX;
            });

        ctx.icons = std::move(newIcons);

    } catch (winrt::hresult_error const& e) {
        Wh_Log(L"DockAnimation: HRESULT error during icon search: %s", e.message().c_str());
    }
}

void InitializeAnimationHooks(void* pThis, FrameworkElement const& taskbarFrame) {
    try {
        DockAnimationContext ctx;
        ctx.taskbarFrame = taskbarFrame;
        ctx.isInitialized = false;
        g_contexts[pThis] = std::move(ctx);
    }
    catch (winrt::hresult_error const& e) {
        Wh_Log(L"DockAnimation: Failed to initialize context for %p: %s",
               pThis, e.message().c_str());
    }
}

// Main animation loop (pulse)
void OnCompositionTargetRendering(winrt::Windows::Foundation::IInspectable const&,
                                  winrt::Windows::Foundation::IInspectable const&) {
    if (g_unloading) {
        // Unloading: detach from here (the UI thread) and do nothing else.
        try {
            if (g_isRenderingHooked.exchange(false)) {
                Media::CompositionTarget::Rendering(g_renderingToken);
            }
        } catch (...) {
        }
        return;
    }
    try {
        auto now = std::chrono::steady_clock::now();

        double deltaTime = std::chrono::duration<double, std::milli>(now - g_lastRenderTime).count();
        g_lastRenderTime = now;

        double dtSec = std::max(0.0, deltaTime) / 1000.0;

        double intensityChange = deltaTime / g_settings.focusDuration;
        double currentIntensity = g_animationIntensity.load();

        if (g_isMouseInside) {
            // FocusIn
            currentIntensity = std::min(1.0, currentIntensity + intensityChange);
        } else {
            // FocusOut: the target drops to rest at once and the QUICK spring carries the shrink,
            // so the exit is a single soft motion (and faster than the entry).
            currentIntensity = 0.0;
        }

        g_animationIntensity = currentIntensity;

        void* pThis_key = g_activeContextKey.load();
        if (pThis_key == nullptr) {
            if (currentIntensity <= 0.0) {
                Media::CompositionTarget::Rendering(g_renderingToken);
                g_isRenderingHooked = false;
            }
            return;
        }

        auto it = g_contexts.find(pThis_key);
        if (it == g_contexts.end()) return;

        auto& ctx = it->second;

        // Stop only once every icon has settled at rest: stopping on intensity alone snapped icons
        // that were still shrinking back to full size in one frame.
        if (!g_isMouseInside && currentIntensity <= 0.0 && g_pops.empty() && g_dockSettled) {
            Media::CompositionTarget::Rendering(g_renderingToken);
            g_isRenderingHooked = false;

            ResetAllIconScales(ctx.icons);
            ctx.isInitialized = false;
            ctx.icons.clear();

            g_activeContextKey = nullptr;
            g_lastMouseX = -1.0;
            g_isBouncing = false;
            return;
        }

        if (!ctx.isInitialized) {
            RefreshIconPositions(ctx);
            ctx.isInitialized = true;
        }

        // Dirty-check
        if (g_isMouseInside) {
            auto sinceCheck = std::chrono::duration_cast<std::chrono::milliseconds>(
                now - ctx.lastDirtyCheck).count();

            if (sinceCheck > 300) {
                ctx.lastDirtyCheck = now;

                auto frame = ctx.taskbarFrame.get();
                if (frame) {
                    auto host = ctx.iconHost.get();
                    if (!host) {
                        host = FindIconHost(frame);
                        if (host) ctx.iconHost = host;
                    }

                    if (host) {
                        HostSignature sig = ComputeHostSignature(host);

                        if (SigDifferent(sig, ctx.lastSig)) {
                            RefreshIconPositions(ctx);
                        } else {
                            RebaseIconGeometryFast(ctx);
                        }

                        ctx.lastSig = sig;

                        double mx = g_lastMouseX.load();
                        if (mx == -1.0) mx = 0.0;
                        (void)mx;
                    }
                }
            }
        }

        if (ctx.icons.empty()) {
            if (ctx.isInitialized) {
                RefreshIconPositions(ctx);
            }
            if (ctx.icons.empty()) {
                // Nothing to animate: don't keep the frame clock (and a tree walk per frame) running.
                g_dockSettled = true;
                g_pops.clear();
                if (g_isRenderingHooked.exchange(false)) {
                    Media::CompositionTarget::Rendering(g_renderingToken);
                }
                return;
            }
        }

        if (g_settings.disableBounce) {
            g_isBouncing = false;
        } else {
            auto elapsedSinceMove =
                std::chrono::duration_cast<std::chrono::milliseconds>(
                    now - g_lastSignificantMoveTime)
                    .count();

            if (g_isMouseInside && elapsedSinceMove > g_settings.bounceDelay) {
                if (!g_isBouncing.exchange(true)) {
                    g_bounceStartTime = now;
                }
            } else {
                g_isBouncing = false;
            }
        }

        double mouseX = g_lastMouseX.load();
        if (mouseX == -1.0) mouseX = 0.0;

        ApplyAnimation(mouseX, ctx, currentIntensity, dtSec);
        if (g_dockSettled && g_isMouseInside && currentIntensity >= 1.0) {
            if (g_isRenderingHooked.exchange(false)) {
                Media::CompositionTarget::Rendering(g_renderingToken);
            }
        }
    } catch (...) {
        if (g_isRenderingHooked.exchange(false)) {
            Media::CompositionTarget::Rendering(g_renderingToken);
        }
    }
}

// Hooking
// Pointer event hooks (new approach: activates mod immediately)
using TaskbarFrame_OnPointerMoved_t = int(WINAPI*)(void* pThis, void* pArgs);
TaskbarFrame_OnPointerMoved_t TaskbarFrame_OnPointerMoved_Original;

int WINAPI TaskbarFrame_OnPointerMoved_Hook(void* pThis, void* pArgs) {
    auto original = [=]() {
        return TaskbarFrame_OnPointerMoved_Original(pThis, pArgs);
    };
    if (g_unloading)
        return original();
    FrameworkElement element = nullptr;
    ((IUnknown*)pThis)->QueryInterface(winrt::guid_of<FrameworkElement>(), winrt::put_abi(element));
    if (!element)
        return original();
    auto className = winrt::get_class_name(element);
    if (className != L"Taskbar.TaskbarFrame")
        return original();
    Input::PointerRoutedEventArgs args = nullptr;
    ((IUnknown*)pArgs)->QueryInterface(winrt::guid_of<Input::PointerRoutedEventArgs>(), winrt::put_abi(args));
    if (!args)
        return original();
    TrayEnsure(element);
    // Initialize animation hooks only once
    if (g_contexts.find(pThis) == g_contexts.end()) {
        InitializeAnimationHooks(pThis, element);
    }
    // Forward event to existing logic
    OnTaskbarPointerMoved(pThis, args);
    return original();
}

// 1.9.7: runs on every taskbar layout pass, which includes the first one after the tree is (re)created, so the
// tray is handled without waiting for the pointer. After the original so the tray's realized children exist.
using TaskbarFrame_MeasureOverride_t =
    int(WINAPI*)(void* pThis, winrt::Windows::Foundation::Size size, winrt::Windows::Foundation::Size* resultSize);
TaskbarFrame_MeasureOverride_t TaskbarFrame_MeasureOverride_Original;
int WINAPI TaskbarFrame_MeasureOverride_Hook(void* pThis, winrt::Windows::Foundation::Size size,
                                             winrt::Windows::Foundation::Size* resultSize) {
    int ret = TaskbarFrame_MeasureOverride_Original(pThis, size, resultSize);
    if (!g_unloading && !g_trayAttached.load()) {
        try {
            FrameworkElement element = nullptr;
            ((IUnknown*)pThis)->QueryInterface(winrt::guid_of<FrameworkElement>(), winrt::put_abi(element));
            if (element) TrayEnsure(element);
        } catch (...) {
        }
    }
    return ret;
}

using TaskbarFrame_OnPointerExited_t = int(WINAPI*)(void* pThis, void* pArgs);
TaskbarFrame_OnPointerExited_t TaskbarFrame_OnPointerExited_Original;

int WINAPI TaskbarFrame_OnPointerExited_Hook(void* pThis, void* pArgs) {
    auto original = [=]() {
        return TaskbarFrame_OnPointerExited_Original(pThis, pArgs);
    };
    if (g_unloading)
        return original();
    FrameworkElement element = nullptr;
    ((IUnknown*)pThis)->QueryInterface(winrt::guid_of<FrameworkElement>(), winrt::put_abi(element));
    if (!element)
        return original();
    auto className = winrt::get_class_name(element);
    if (className != L"Taskbar.TaskbarFrame")
        return original();
    OnTaskbarPointerExited(pThis);
    return original();
}

void LoadSettings() {
    int rawScale = Wh_GetIntSetting(L"MaxScale");

    if (rawScale < 101) {
        rawScale = 101;
    } else if (rawScale > 220) {
        rawScale = 220;
    }

    g_settings.animationType = Wh_GetIntSetting(L"AnimationType");
    g_settings.maxScale = (double)rawScale / 100.0;

    g_settings.effectRadius = Wh_GetIntSetting(L"EffectRadius");
    if (g_settings.effectRadius <= 0) g_settings.effectRadius = 100;

    g_settings.spacingFactor = (double)Wh_GetIntSetting(L"SpacingFactor") / 100.0;
    if (g_settings.spacingFactor < 0.0) g_settings.spacingFactor = 0.5;

    g_settings.bounceDelay = Wh_GetIntSetting(L"BounceDelay");
    if (g_settings.bounceDelay < 0) g_settings.bounceDelay = 100;

    g_settings.focusDuration = (double)Wh_GetIntSetting(L"FocusDuration");
    if (g_settings.focusDuration <= 0) g_settings.focusDuration = 150.0;

    g_settings.mirrorAnimation = (bool)Wh_GetIntSetting(L"MirrorForTopTaskbar");
    g_settings.disableVerticalBounce = (bool)Wh_GetIntSetting(L"DisableVerticalBounce");
    g_settings.taskbarLabelsMode = (bool)Wh_GetIntSetting(L"TaskbarLabelsMode");
    g_settings.excludeSystemButtonsMode = Wh_GetIntSetting(L"ExcludeSystemButtonsMode");

    g_settings.lerpSpeed = (double)Wh_GetIntSetting(L"LerpSpeed");
    if (g_settings.lerpSpeed < 0) g_settings.lerpSpeed = 0;
    if (g_settings.lerpSpeed > 60) g_settings.lerpSpeed = 60;

    g_settings.disableBounce = (bool)Wh_GetIntSetting(L"DisableBounce");

}

HMODULE GetTaskbarViewModuleHandle() {
    HMODULE module = GetModuleHandle(L"Taskbar.View.dll");
    if (!module) module = GetModuleHandle(L"ExplorerExtensions.dll");
    return module;
}

bool HookTaskbarViewDllSymbols(HMODULE module) {
    // Taskbar.View.dll
    WindhawkUtils::SYMBOL_HOOK taskbarViewHooks[] = {
        {
            {
                LR"(public: virtual int __cdecl winrt::impl::produce<struct winrt::Taskbar::implementation::TaskbarFrame,struct winrt::Windows::UI::Xaml::Controls::IControlOverrides>::OnPointerMoved(void *))"
            },
            &TaskbarFrame_OnPointerMoved_Original,
            TaskbarFrame_OnPointerMoved_Hook,
        },
        {
            {
                LR"(public: virtual int __cdecl winrt::impl::produce<struct winrt::Taskbar::implementation::TaskbarFrame,struct winrt::Windows::UI::Xaml::Controls::IControlOverrides>::OnPointerExited(void *))"
            },
            &TaskbarFrame_OnPointerExited_Original,
            TaskbarFrame_OnPointerExited_Hook,
        },
        {
            {
                LR"(public: virtual int __cdecl winrt::impl::produce<struct winrt::Taskbar::implementation::TaskbarFrame,struct winrt::Windows::UI::Xaml::IFrameworkElementOverrides>::MeasureOverride(struct winrt::Windows::Foundation::Size,struct winrt::Windows::Foundation::Size *))"
            },
            &TaskbarFrame_MeasureOverride_Original,
            TaskbarFrame_MeasureOverride_Hook,
            true,  // Optional: without it the tray is still handled on the first pointer move over the taskbar.
        },
    };
    if (!HookSymbols(module, taskbarViewHooks, ARRAYSIZE(taskbarViewHooks))) {
        Wh_Log(L"DockAnimation: HookSymbols failed.");
        return false;
    }
    Wh_Log(L"DockAnimation: HookSymbols succeeded (Pointer events only).");
    return true;
}

using LoadLibraryExW_t = decltype(&LoadLibraryExW);
LoadLibraryExW_t LoadLibraryExW_Original;

// Lazy hook path (if Taskbar.View.dll loads later)
HMODULE WINAPI LoadLibraryExW_Hook(LPCWSTR lpLibFileName, HANDLE hFile, DWORD dwFlags) {
    HMODULE module = LoadLibraryExW_Original(lpLibFileName, hFile, dwFlags);
    if (!module) return module;

    if (!g_taskbarViewDllLoaded && GetTaskbarViewModuleHandle() == module) {
        if (!g_taskbarViewDllLoaded.exchange(true)) {
            Wh_Log(L"DockAnimation: Taskbar.View.dll loaded, hooking symbols...");
            if (HookTaskbarViewDllSymbols(module)) {
                if (!g_hooksApplied.exchange(true)) {
                    Wh_ApplyHookOperations();
                    Wh_Log(L"DockAnimation: Hooks applied (slow path).");
                }
            }
        }
    }
    return module;
}

// Windhawk entry points
BOOL Wh_ModInit() {
    Wh_Log(L"DockAnimation: Wh_ModInit");
    LoadSettings();

    if (HMODULE taskbarViewModule = GetTaskbarViewModuleHandle()) {
        g_taskbarViewDllLoaded = true;
        if (!HookTaskbarViewDllSymbols(taskbarViewModule)) return FALSE;
    } else {
        HMODULE kernelBaseModule = GetModuleHandle(L"kernelbase.dll");
        auto pKernelBaseLibraryExW =
            (decltype(&LoadLibraryExW))GetProcAddress(kernelBaseModule, "LoadLibraryExW");
        WindhawkUtils::SetFunctionHook(
            pKernelBaseLibraryExW,
            LoadLibraryExW_Hook,
            &LoadLibraryExW_Original);
    }
    return TRUE;
}

void Wh_ModAfterInit() {
    Wh_Log(L"DockAnimation: Wh_ModAfterInit");

    if (g_taskbarViewDllLoaded) {
        g_hooksApplied = true;
        Wh_Log(L"DockAnimation: Hooks already applied by Windhawk (fast path).");
    }
}

typedef void (*RunFromWindowThreadProc_t)(PVOID);

bool RunFromWindowThread(HWND hWnd,
                         RunFromWindowThreadProc_t proc,
                         PVOID procParam) {
    static const UINT runFromWindowThreadRegisteredMsg =
        RegisterWindowMessage(L"Windhawk_RunFromWindowThread_" WH_MOD_ID);
    struct RUN_FROM_WINDOW_THREAD_PARAM {
        RunFromWindowThreadProc_t proc;
        PVOID procParam;
        bool done;
    };

    DWORD dwThreadId = GetWindowThreadProcessId(hWnd, nullptr);
    if (dwThreadId == 0) {
        return false;
    }

    if (dwThreadId == GetCurrentThreadId()) {
        proc(procParam);
        return true;
    }

    HHOOK hook = SetWindowsHookEx(
        WH_CALLWNDPROC,
        [](int nCode, WPARAM wParam, LPARAM lParam) -> LRESULT {
            if (nCode == HC_ACTION) {
                const CWPSTRUCT* cwp = (const CWPSTRUCT*)lParam;
                if (cwp->message == runFromWindowThreadRegisteredMsg) {
                    RUN_FROM_WINDOW_THREAD_PARAM* param =
                        (RUN_FROM_WINDOW_THREAD_PARAM*)cwp->lParam;
                    param->proc(param->procParam);
                    param->done = true;
                }
            }
            return CallNextHookEx(nullptr, nCode, wParam, lParam);
        },
        nullptr, dwThreadId);
    if (!hook) {
        return false;
    }

    RUN_FROM_WINDOW_THREAD_PARAM param;
    param.proc = proc;
    param.procParam = procParam;
    param.done = false;
    SendMessage(hWnd, runFromWindowThreadRegisteredMsg, 0, (LPARAM)&param);

    UnhookWindowsHookEx(hook);
    // False when the message never reached the window's thread (e.g. the window was destroyed meanwhile).
    return param.done;
}

void Wh_ModBeforeUninit() {
    g_unloading = true;
    Wh_Log(L"DockAnimation: Wh_ModBeforeUninit (safe cleanup)");

    g_activeContextKey = nullptr;
    g_isBouncing = false;
    g_isMouseInside = false;
    g_animationIntensity = 0.0;

    // Wh_ModBeforeUninit runs on Windhawk's thread: the hop list, the click handlers and the frame handler all
    // belong to the taskbar UI thread, so they are torn down there.
    auto teardownOnUiThread = [](PVOID) {
        try {
            UnhookPopClicks();
        } catch (...) {
        }
        try {
            UnwatchParkedButtons();
        } catch (...) {
        }
        TrayUnwatch();
        try {
            if (g_isRenderingHooked.exchange(false)) {
                Media::CompositionTarget::Rendering(g_renderingToken);
            }
        } catch (...) {
        }
        try {
            for (auto& pair : g_contexts) {
                auto& ctx = pair.second;
                ResetAllIconScales(ctx.icons);
            }
            g_contexts.clear();
        } catch (...) {
        }
    };

    HWND hTaskbar = FindWindow(L"Shell_TrayWnd", NULL);
    bool ranOnUi = hTaskbar && RunFromWindowThread(hTaskbar, teardownOnUiThread, nullptr);
    if (!ranOnUi && hTaskbar) {
        // The tray window went away under us: try the current one once (taskbar recreated).
        HWND again = FindWindow(L"Shell_TrayWnd", NULL);
        if (again) {
            ranOnUi = RunFromWindowThread(again, teardownOnUiThread, nullptr);
            if (!ranOnUi) {
                // A taskbar exists but its thread couldn't be reached: don't touch its XAML from this thread.
                // g_unloading makes a running frame handler detach itself on its own thread.
                Wh_Log(L"DockAnimation: teardown could not reach the taskbar thread; skipped");
            }
            hTaskbar = again;
        } else {
            hTaskbar = nullptr;
        }
    }
    if (!ranOnUi && !hTaskbar) {
        // No taskbar window at all: nothing is rendering on it, clean up here as before.
        try {
            UnhookPopClicks();
            TrayUnwatch();
            if (g_isRenderingHooked.exchange(false)) {
                Media::CompositionTarget::Rendering(g_renderingToken);
            }
        } catch (...) {
        }
        g_contexts.clear();
    }
    g_taskbarViewDllLoaded = false;
    g_hooksApplied = false;
}

void Wh_ModSettingsChanged() {
    LoadSettings();

    HWND hTaskbar = FindWindow(L"Shell_TrayWnd", NULL);
    if (hTaskbar) {
        RunFromWindowThread(
            hTaskbar,
            [](PVOID) {
                try {
                    for (auto& pair : g_contexts) {
                        auto& ctx = pair.second;
                        ResetAllIconScales(ctx.icons);
                        ctx.isInitialized = false;
                        ctx.icons.clear();
                    }
                    g_isBouncing = false;
                } catch (...) {}
            },
            nullptr);
    }
}

