# One-off source edit of radial\lookup.inc (2026-11-27, after edit-lookup-images.py): feel faster.
# - The text model starts loading the moment the tap lands, in parallel with finding the word.
# - Plain-text answers (English words, English sentences) stream in as the model writes them.
# - Models stay loaded 45 s after a lookup (was: unloaded at once), so the next lookup skips the load.
# - Pictures go to the vision model at 384 px (was 512): fewer image tokens to read.
import os
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'lookup.inc')
s = open(p, encoding='utf-8').read()


def rep(a, b, count=1):
    global s
    n = s.count(a)
    assert n == count, (n, a[:80])
    s = s.replace(a, b)


rep('constexpr int kLookupImageSide = 512;', 'constexpr int kLookupImageSide = 384;')
rep('constexpr char kLookupVisionModel[] = "qwen3.5:4b";\n',
    'constexpr char kLookupVisionModel[] = "qwen3.5:4b";\n'
    '// Seconds a model stays loaded after a lookup: the next one within that time skips the load.\n'
    'constexpr char kLookupKeepAlive[] = "\\"45s\\"";\n')

# keep_alive everywhere
rep('LkJsonEscape(prompt) + "\\",\\"stream\\":false,\\"think\\":false,\\"keep_alive\\":0," +',
    'LkJsonEscape(prompt) + "\\",\\"stream\\":" + (json ? "false" : "true") +\n'
    '                       ",\\"think\\":false,\\"keep_alive\\":" + kLookupKeepAlive + "," +')
rep('''"\\"],\\"stream\\":true,\\"think\\":false,\\"keep_alive\\":0,"''',
    '''"\\"],\\"stream\\":true,\\"think\\":false,\\"keep_alive\\":" + kLookupKeepAlive + ","''')

# Generic streaming call, used by the vision model and the plain-text answers.
rep('''static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text) {''',
    '''static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text);

static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text) {''')
rep('''                       "\\"temperature\\":0.3}}";
    HINTERNET ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_NO_PROXY,''',
    '''                       "\\"temperature\\":0.3}}";
    return LkOllamaStream(job.gen, body, text);
}

// POSTs a streaming /api/generate and posts the text so far (LkKind::AiPartial) as
// it grows. A newer generation (popover closed or a new tap) drops the connection,
// which stops ollama.
static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text) {
    HINTERNET ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_NO_PROXY,''')
s = s.replace('while (ok && !done && LkCurrent(job.gen)) {', 'while (ok && !done && LkCurrent(gen)) {')
s = s.replace('if (grew && now - lastPost >= 120 && LkCurrent(job.gen)) {',
              'if (grew && now - lastPost >= 80 && LkCurrent(gen)) {')
rep('auto* m = new LkMsg{job.gen, LkKind::AiPartial};', 'auto* m = new LkMsg{gen, LkKind::AiPartial};')

# LkOllamaAsk: needs the generation for streaming; plain-text paths stream.
rep('''static bool LkOllamaAsk(LkMode mode, const std::wstring& word, const std::wstring& context,
                        LkAnswer& ans) {
    std::wstring prompt;
    bool json = mode != LkMode::Word;''', '''static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text);

static bool LkOllamaAsk(UINT gen, LkMode mode, const std::wstring& word, const std::wstring& context,
                        LkAnswer& ans) {
    std::wstring prompt;
    // English (Latin-script) sentences are explained in plain text, which streams;
    // other scripts still get a JSON translation + meaning.
    const bool plainPhrase = mode == LkMode::Phrase && !LkHasNonLatin(word);
    bool json = mode != LkMode::Word && !plainPhrase;''')
rep('''    } else {
        prompt = L"Text: \\"" + word + L"\\"\\n";''', '''    } else if (plainPhrase) {
        prompt = L"Text: \\"" + word + L"\\"\\n";
        if (LkHasContext(word, context) && context.size() > word.size() + 20) {
            prompt += L"It comes from this passage: \\"" + context + L"\\"\\n";
        }
        prompt += L"In two to four short sentences of plain English, explain what this text says and "
                  L"means, including any idiom, jargon or hard word in it. If it is not English, start "
                  L"with its English translation. No preamble.";
        predict = std::clamp(160 + (int)word.size(), 160, 520);
    } else {
        prompt = L"Text: \\"" + word + L"\\"\\n";''')
rep('''    std::string out;
    std::wstring answer;
    DWORD st = 0;
    if (!LkHttp(L"127.0.0.1", 11434, false, L"POST", L"/api/generate", body, 60000, out,
                st) ||
        st != 200 || !LkJsonStr(out, "response", answer)) {
        return false;
    }''', '''    if (!json) {
        std::wstring text;
        if (!LkOllamaStream(gen, body, text)) return false;
        if (plainPhrase) {
            ans.meaning = text;
        } else {
            ans.note = text;
        }
        return !text.empty();
    }
    std::string out;
    std::wstring answer;
    DWORD st = 0;
    if (!LkHttp(L"127.0.0.1", 11434, false, L"POST", L"/api/generate", body, 60000, out,
                st) ||
        st != 200 || !LkJsonStr(out, "response", answer)) {
        return false;
    }''')
rep('m->ok = LkOllamaAsk(job.mode, job.word, job.context, ans);',
    'm->ok = LkOllamaAsk(job.gen, job.mode, job.word, job.context, ans);')

# Partial text goes to the card the mode shows.
rep('''        case LkKind::AiPartial:  // the vision model's text so far
            g_pop.ai = LkState::Done;
            g_pop.aiText = m->a;
            break;''', '''        case LkKind::AiPartial:  // the model's text so far
            g_pop.ai = LkState::Done;
            if (g_pop.mode == LkMode::Phrase) {
                g_pop.aiMeaning = m->a;
            } else {
                g_pop.aiText = m->a;
            }
            break;''')

# Warm-up: start ollama and load the text model while the word is still being found.
rep('''static void LkRunLookup(const LkJob& job) {''', '''// Loads the text model (an empty prompt only loads it), starting ollama first if needed.
static DWORD WINAPI LkWarmThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    if (LkOllamaUp() || LkOllamaStart()) {
        std::string body = std::string("{\\"model\\":\\"") + kLookupModel +
                           "\\",\\"keep_alive\\":" + kLookupKeepAlive + "}";
        std::string out;
        DWORD st = 0;
        LkHttp(L"127.0.0.1", 11434, false, L"POST", L"/api/generate", body, 30000, out, st);
    }
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

static void LkRunLookup(const LkJob& job) {
    LkStartThread(LkWarmThread, new LkJob{job.gen, job.pt});''')

open(p, 'w', encoding='utf-8', newline='').write(s)
print('edited lookup.inc (snappy)')
