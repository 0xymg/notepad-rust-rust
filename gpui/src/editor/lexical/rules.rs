//! Each entry is compiled once, on first use. Earlier alternatives win ties.
use super::{Block, Class, Rules};
use std::sync::OnceLock;

const C: Option<Block> = Some(("/*", "*/"));
const XML: Option<Block> = Some(("<!--", "-->"));
const STRING: (Class, &str) = (
    "string",
    r#""(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)"#,
);
const NUMBER: (Class, &str) = (
    "number",
    r"\b(?:0[xX][\da-fA-F]+|[0-9][0-9_]*(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?)\b",
);
const BOOL: (Class, &str) = ("boolean", r"(?i:\b(?:true|false|null|nil)\b)");
const HASH: (Class, &str) = ("comment", r"#.*");
const SLASH: (Class, &str) = ("comment", r"//.*");
const VAR: (Class, &str) = ("variable", r"\$(?:\{[^}]+\}|[A-Za-z_][\w:.]*|[0-9]+)");
const TYPE: (Class, &str) = ("type", r"\b[A-Z][A-Za-z0-9_]*\b");
const TAG: (Class, &str) = ("tag", r"</?[a-zA-Z_:][\w.:-]*|/?>");
const ATTR: (Class, &str) = ("attribute", r"[\w.:-]+\s*=");
const DECORATOR: (Class, &str) = ("attribute", r"@@?[\w.]+");
const OP: (Class, &str) = ("operator", r"[-+*/%<>=!&|?:^~]+");
const QUOTED: (Class, &str) = ("string", r#""(?:[^"]|"")*"|'(?:[^']|'')*'"#);

fn code(block: Option<Block>, words: &str, extras: &[(Class, &str)]) -> Rules {
    let list = words
        .split_ascii_whitespace()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    let keywords = format!(r"\b(?:{list})\b");
    let mut patterns = extras.to_vec();
    patterns.extend([STRING, ("keyword", &keywords), BOOL, NUMBER, TYPE, OP]);
    Rules::new(block, &patterns)
}

macro_rules! definitions {
    ($($name:literal => $rules:expr),+ $(,)?) => {
        pub(super) fn get(id:&str) -> Option<&'static Rules> {
            match id {
                $($name => {
                    static RULES: OnceLock<Rules>=OnceLock::new();
                    Some(RULES.get_or_init(|| $rules))
                })+
                _ => None,
            }
        }
        #[cfg(test)]
        pub(super) const NAMES:&[&str]=&[$($name),+];
    }
}

// Dialects supply their own string/comment syntax before the shared words.
// Keep identifiers case-sensitive for languages that distinguish them.
fn dialect(id: &str, block: Option<Block>, extra: &[(Class, &str)]) -> Rules {
    let list = super::super::languages::keywords::words(id)
        .split_ascii_whitespace()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    assert!(!list.is_empty(), "missing keywords for {id}");
    let flags = if matches!(
        id,
        "asn1" | "postscript" | "raku" | "scheme" | "smalltalk" | "csound"
    ) {
        ""
    } else {
        "i"
    };
    let keys = format!(r"(?{flags}:\b(?:{list})\b)");
    let mut patterns = extra.to_vec();
    patterns.extend([("keyword", keys.as_str()), NUMBER, OP]);
    Rules::new(block, &patterns)
}

const DOUBLE: (Class, &str) = ("string", r#""(?:[^"\\]|\\.|"")*(?:"|$)"#);
const SEMI: (Class, &str) = ("comment", r";.*");
const PERCENT: (Class, &str) = ("comment", r"%.*");
const BASIC_HEX: (Class, &str) = ("number", r"(?i:&h[0-9a-f]+|\$[0-9a-f]+)");

definitions! {
    "asn1" => dialect("asn1", C, &[("comment",r"--.*"), DOUBLE, ("number",r"'[\dA-Fa-f ]+'[BH]"), ("operator",r"::=|\.\."), ("type",r"\b[A-Z][\w-]*\s+::=")]),
    "avs" => dialect("avs", C, &[HASH,STRING,BOOL,("color",r"\$[a-fA-F0-9]{6,8}")]),
    "baanc" => dialect("baanc",None,&[("comment",r"\|.*"),DOUBLE,("preproc",r"^\s*#\w+"),("label",r"^\s*[\w.]+:")]),
    "blitzbasic" => dialect("blitzbasic",None,&[SEMI,DOUBLE,BASIC_HEX,("label",r"^\s*\.\w+"),("variable",r"\b\w+[$%#]")]),
    "csound" => dialect("csound",C,&[SEMI,SLASH,DOUBLE,TAG,("preproc",r"#\w+"),("variable",r"\b(?:p\d+|g?[aikS][A-Z_0-9]\w*)\b")]),
    "errorlist" => Rules::new(None,&[
        ("keyword",r"(?i:\b(?:fatal error|error|warning|note|hint|panic|failed|exception)\b)"),
        ("number",r":\d+(?::\d+)?|\(\d+(?:,\d+)?\)"),
        ("constant",r"\b[A-Z]\d{3,5}\b"),("property",r"[\w./\\-]+\.\w+"),DOUBLE]),
    "escseq" => Rules::new(None,&[
        ("keyword",r"(?:\x1b\[|\u{9b})[0-?]*[ -/]*[@-~]"),
        ("string",r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"),
        ("constant",r"\x1b[ -/]*[0-~]|[\x00-\x08\x0b\x0c\x0e-\x1f]")]),
    "escript" => dialect("escript",C,&[SLASH,STRING,("operator",r":=|::|\.\."),BOOL]),
    "forth" => dialect("forth",Some(("(",")")),&[("comment",r"\\(?:\s.*|$)"),("string",r#"(?i:[.sc]")\s[^"]*"?"#),("keyword",r":\s+\S+|;|\+LOOP\b"),("number",r"[$%#][[:xdigit:]]+")]),
    "freebasic" => dialect("freebasic",Some(("/'","'/")),&[("comment",r"(?i:'.*|^\s*rem\b.*)"),("preproc",r"#\w+"),DOUBLE,BASIC_HEX,BOOL]),
    "gui4cli" => dialect("gui4cli",None,&[SLASH,STRING,VAR,("preproc",r"#(?:##|\w+)")]),
    "hollywood" => dialect("hollywood",C,&[SEMI,STRING,("preproc",r"@\w+"),("constant",r"#\w+|\$[\da-fA-F]+"),BOOL]),
    "kix" => dialect("kix",None,&[SEMI,STRING,VAR,("constant",r"@\w+|%\w+%"),("label",r"^\s*:\w+")]),
    "mssql" => dialect("mssql",C,&[("comment",r"--.*"),("string",r#"(?i:N)?'(?:[^']|'')*'?"#), DOUBLE,("property",r"\[(?:[^\]]|\]\])*\]"),("variable",r"@@?[\w$#]+|##?[\w$#]+")]),
    "mmixal" => dialect("mmixal",None,&[PERCENT,("comment",r"^\*.*"),STRING,("variable",r"\$\d+"),("number",r"#[\da-fA-F]+"),("label",r"\b\d[HFB]\b")]),
    "nfo" => Rules::new(None,&[("keyword",r"[─-╿]+"),("constant",r"[▀-▟]+"),("string",r"https?://[^\s]+"),("label",r"(?i:\b(?:title|author|date|version|release|group)\s*:)"),("number",r"\b\d+(?:\.\d+)+\b")]),
    "nncrontab" => dialect("nncrontab",None,&[("comment",r"\\\s.*"),("keyword",r"#\(|\)#"),("attribute",r"(?i:\b(?:time|action|rule|task|days|months|watchdir|watchfile|startin):)"),DOUBLE,("variable",r"%[^%]+%")]),
    "oscript" => dialect("oscript",C,&[SLASH,STRING,("variable",r"[$.]\w+"),BOOL]),
    "postscript" => dialect("postscript",None,&[PERCENT,("string",r"\((?:[^()\\]|\\.)*\)|<[a-fA-F0-9\s]+>"),("variable",r"/{1,2}[\w.-]+"),("operator",r"<<|>>|[{}\[\]]")]),
    "purebasic" => dialect("purebasic",None,&[SEMI,DOUBLE,BASIC_HEX,("constant",r"#\w+"),("variable",r"\*\w+"),("type",r"\.\w+")]),
    "raku" => dialect("raku",Some(("#\x60{","}")),&[HASH,STRING,("variable",r"[$@%&][!.*?^:=~+]?[a-zA-Z_][\w'-]*|\$[0-9]+"),("operator",r"~~|=>|->|::|\.\.")]),
    "rebol" => dialect("rebol",None,&[SEMI,DOUBLE,("string",r"\{[^}]*\}|%[^\s]+"),("type",r"\b[\w-]+!"),("variable",r"[\w-]+:|[':][\w-]+"),("number",r"\b\d+x\d+\b")]),
    "registry" => Rules::new(None,&[
        ("comment",r"^\s*[;#].*"),("keyword",r"(?i:^Windows Registry Editor Version [0-9.]+|^REGEDIT4|dword:|hex(?:\([\da-f]+\))?:)"),
        ("label",r"^\s*\[-?HKEY_[^\]]+\]"),DOUBLE,("property",r"@"),("number",r"(?i:\b[0-9a-f]{2,8}\b)"),OP]),
    "rc" => dialect("rc",C,&[SLASH,("preproc",r"^\s*#\s*\w+"),DOUBLE,("constant",r"\b(?:ID[A-Z]*|WS|DS|BS|ES|LBS|SS)_[\w]+\b")]),
    "sas" => dialect("sas",C,&[("comment",r"^\s*%?\*[^;]*;"),QUOTED,("preproc",r"%\w+"),("variable",r"&+\w+\.?"),("type",r"\$\w*\d+\.")]),
    "scheme" => dialect("scheme",Some(("#|","|#")),&[SEMI,DOUBLE,("boolean",r"#[tf]\b"),("constant",r"#\\\S+|'\w[\w-]*"),("keyword",r"\b(?:set!|let\*|call/cc)|#(?:lang|include)\b"),("number",r"#[boxd][\da-fA-F]+")]),
    "smalltalk" => dialect("smalltalk",Some(("\"","\"")),&[("string",r"'(?:[^']|'')*'|\$."),("constant",r"#[\w:]+"),("function",r"\b\w+:"),("operator",r":=|\^"),TYPE]),
    "spice" => dialect("spice",None,&[("comment",r"^\s*\*.*|[;$].*"),("keyword",r"^\s*\.[a-zA-Z]\w*"),("label",r"(?i:^\s*[rclvdiqmxefghbjtuks]\w*)"),("number",r"(?i:\b\d+(?:\.\d+)?(?:e[+-]?\d+)?(?:meg|mil|[tgkmunpf])?\b)"),DOUBLE]),
    "stx" => dialect("stx",Some(("(*","*)")),&[SLASH,QUOTED,("operator",r":=|=>|<>|\.\."),("variable",r"%[IQM][XBWDL]?\d+(?:\.\d+)*"),("number",r"(?i:(?:t|time|date|dt|tod|2|8|16)#[\w.:+-]+)")]),
    "srec" => Rules::new(None,&[("keyword",r"^S[0-35-9]"),("number",r"[A-Fa-f0-9]{2}")]),
    "tehex" => Rules::new(None,&[("keyword",r"^%[\da-fA-F]{2}[368]"),("number",r"[A-Fa-f0-9]+")]),
    "tex" => Rules::new(None,&[("keyword",r"\\(?:[a-zA-Z@]+|.)"),PERCENT,("variable",r"#[1-9]"),("operator",r"\$\$?|[{}&_^~]"),NUMBER]),
    "txt2tags" => Rules::new(None,&[("preproc",r"(?i:^%!(?:encoding|target|options|include|style|toc|preproc|postproc):)"),PERCENT,("keyword",r"^\s*[=+]{1,5}.*[=+]\s*$"),("string",r"\*\*[^*]+\*\*|//[^/]+//|__[^_]+__|\[[^\]]+\]"),("operator",r"^\s*[-+:|]\s")]),
    "visualprolog" => dialect("visualprolog",C,&[PERCENT,STRING,("variable",r"\b[A-Z_]\w*"),("operator",r":-|->|::")]),
    "autoit" => Rules::new(None, &[
        ("comment", r";.*"), QUOTED, VAR, ("constant", r"@[A-Za-z_]\w*"),
        ("preproc", r"^\s*#[\w-]+"),
        ("keyword", r"(?i:\b(?:and|byref|case|const|continuecase|continueloop|default|dim|do|else|elseif|endfunc|endif|endselect|endswitch|enum|exit|exitloop|for|func|global|if|in|local|next|not|or|redim|return|select|static|step|switch|then|to|until|volatile|wend|while|with|endwith)\b)"),
        BOOL, NUMBER, OP]),
    "batch" => Rules::new(None,&[
        ("comment",r"(?i:^\s*@?(?:rem\b|::).*)"),("label",r"^\s*:\w+"),
        ("keyword",r"(?i:\b(?:echo|set|setlocal|endlocal|if|else|exist|for|in|do|goto|call|pause|exit|copy|del|pushd|popd|cd|start|shift|errorlevel|not|defined|off|on)\b)"),
        ("variable",r"%[^%]+%|%[0-9*]|%%\w|![^!]+!"),STRING,NUMBER]),
    "clojure" => code(None,"ns def defn defmacro defonce defrecord defprotocol fn let loop recur if if-let do when cond case for doseq try catch finally throw require import quote var and or not new",
        &[("comment",r";.*"),("constant",r"::?[\w./-]+")]),
    "cobol" => Rules::new(None, &[
        ("comment", r"^[ 0-9]{6}[*/].*|\*>.*"),
        ("preproc", r"^\s*>>[\w-]+"), QUOTED,
        ("type", r"(?i:\bPIC(?:TURE)?\s+(?:IS\s+)?[S9XAVZP0B+*$,()/.-]+)"),
        ("keyword", r"(?i:\b(?:accept|add|call|cancel|close|compute|continue|copy|data|display|divide|division|else|end-(?:evaluate|if|perform|program|read|write)|environment|evaluate|exit|fd|file|goback|identification|if|initialize|inspect|linkage|local-storage|move|multiply|open|perform|procedure|program-id|read|redefines|replace|return|rewrite|section|select|set|stop|string|subtract|unstring|until|using|value|when|working-storage|write)\b)"),
        BOOL, NUMBER, OP]),
    "csv" => Rules::new(None,&[("string",r#""(?:[^"]|"")*""#),("keyword",","),NUMBER,BOOL,("property",r#"[^,"]+"#)]),
    "dart" => code(C,"abstract as assert async await break case catch class const continue covariant default deferred do dynamic else enum export extends extension external factory final finally for get hide if implements import in interface is late library mixin new on operator part required rethrow return sealed set show static super switch sync this throw try typedef var void while with yield int double bool",
        &[SLASH,DECORATOR]),
    "dockerfile" => Rules::new(None,&[HASH,("keyword",r"(?i:^\s*(?:FROM|RUN|CMD|LABEL|MAINTAINER|EXPOSE|ENV|ADD|COPY|ENTRYPOINT|VOLUME|USER|WORKDIR|ARG|ONBUILD|STOPSIGNAL|HEALTHCHECK|SHELL)\b|\bAS\b)"),
        ("attribute",r"--[\w-]+(?:=\S+)?"),VAR,STRING,NUMBER,("constant",r"[\w./-]+:[\w.-]+")]),
    "dotenv" => Rules::new(None,&[HASH,("keyword",r"^\s*export\b"),("property",r"[A-Za-z_][\w.-]*\s*="),STRING,VAR,BOOL,NUMBER,("string",r#"[^\s#$'"]+"#)]),
    "erlang" => code(None,"after begin case catch cond end fun if let of query receive try when andalso orelse maybe else div rem not or xor band bor bnot bsl bsr",
        &[("comment","%.*"),("preproc",r"^-[a-z_]+")]),
    "gdscript" => code(None,"class class_name extends is in as self signal func static const enum var breakpoint preload await yield assert void pass return match if elif else for while break continue and or not int float bool",
        &[HASH,DECORATOR,VAR]),
    "gitignore" => Rules::new(None,&[("comment","^#.*"),("keyword",r"^!"),("operator",r"\*+|\?|\[[^]]+\]"),("string",r"\\.|[^*?\\\[\]!]+")]),
    "haskell" => code(Some(("{-","-}")),"as case class data default deriving do else family forall foreign hiding if import in infix infixl infixr instance let module newtype of qualified then type where",
        &[("comment","--.*"),("operator","::|->|=>|<-")]),
    "hcl" => code(C,"terraform resource data module provider variable output locals dynamic content backend required_providers for in if depends_on lifecycle count for_each validation provisioner connection moved import",
        &[HASH,SLASH,("property",r"\b[\w-]+\s*="),("variable",r"\b(?:var|local|module|each|count|data|path|terraform)\.[\w.-]+")]),
    "ini" => Rules::new(None,&[("comment","[;#].*"),("type",r"^\s*\[[^]]+\]"),("property",r"^\s*[^;#:=\s][^=:]*[=:]"),STRING,NUMBER,BOOL,("string",r#"[^\s;#'"]+"#)]),
    "inno" => Rules::new(Some(("(*", "*)")), &[
        ("comment", r"^\s*;.*"), SLASH, ("type", r"^\s*\[[\w.]+\]"),
        ("preproc", r"^\s*#[\w-]+"), QUOTED,
        ("constant", r"\{[^{}\r\n]+\}"), ("property", r"\b[\w.]+\s*(?::|=)"),
        ("keyword", r"(?i:\b(?:and|array|begin|case|const|div|do|else|end|except|finally|for|function|if|mod|not|or|procedure|record|repeat|then|to|try|type|until|var|while|with)\b)"),
        BOOL, NUMBER, OP]),
    "ihex" => Rules::new(None, &[("invalid", r"\S[^\r\n]*")]),
    "json5" => Rules::new(C,&[SLASH,("property",r#"(?:[a-zA-Z_$][\w$]*|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*:"#),STRING,NUMBER,BOOL,("constant",r"\b(?:NaN|Infinity)\b")]),
    "latex" => Rules::new(None,&[("comment","%.*"),("keyword",r"\\(?:[a-zA-Z@]+\*?|.)"),("string",r"\$[^$]*\$"),("type",r"\{[^{}\\]*\}"),NUMBER]),
    "nginx" => Rules::new(None,&[HASH,STRING,VAR,("keyword",r"(?:^|[;{])\s*[a-zA-Z_][\w-]*"),("constant",r"\b(?:on|off|default_server|ssl|http2)\b"),NUMBER]),
    "objc" => code(C,"auto break case char const continue default do double else enum extern float for goto if inline int long register return short signed sizeof static struct switch typedef union unsigned void volatile while id self super nil YES NO instancetype",
        &[SLASH,("preproc",r"^\s*#\s*\w+"),DECORATOR]),
    "pascal" => Rules::new(Some(("{","}")),&[SLASH,("comment",r"\(\*.*?\*\)"),("keyword",r"(?i:\b(?:program|unit|uses|interface|implementation|begin|end|class|type|var|const|array|record|of|if|then|else|while|do|repeat|until|for|to|downto|function|procedure|case|with|try|except|finally|integer|string|boolean|real|div|mod|and|or|not)\b)"),STRING,NUMBER,BOOL,OP]),
    "perl" => code(None,"use strict warnings my our local sub package require if elsif else unless while until for foreach last next redo return print say die eval chomp split join shift push pop defined undef qw qr eq ne and or not",
        &[HASH,("variable",r"[$@%][\w:]+")]),
    "powershell" => Rules::new(Some(("<#","#>")),&[HASH,STRING,("constant",r"(?i:\$(?:true|false|null)\b)"),VAR,
        ("function",r"\b[A-Za-z]+-[A-Za-z][\w-]*"),("keyword",r"(?i:\b(?:function|param|begin|process|end|filter|class|if|elseif|else|switch|foreach|in|for|while|do|try|catch|finally|throw|return|break|continue|exit|using|workflow)\b)"),
        ("attribute",r"-[\w-]+"),("type",r"\[[\w.]+\]"),NUMBER]),
    "prisma" => code(C,"generator datasource model view enum type provider url output previewFeatures relationMode directUrl fields references onDelete onUpdate map name sort",
        &[SLASH,DECORATOR]),
    "properties" => Rules::new(None,&[("comment",r"^\s*[#!].*"),("property",r"^\s*(?:\\.|[^\s:=\\])+\s*[=:]?"),("string.escape",r"\\(?:u[0-9a-fA-F]{4}|.)"),BOOL,NUMBER,("string",r"[^\s\\]+")]),
    "r" => code(None,"function if else repeat while for in next break return library require source TRUE FALSE NULL NA NaN Inf",
        &[HASH,("operator",r"<-|->|%[^%]+%|\|>"),("variable",r"\$[\w.]+")]),
    "tsv" => Rules::new(None,&[("keyword",r"\t"),STRING,NUMBER,BOOL,("property",r"[^\t]+")]),
    "vb" => Rules::new(None,&[("comment",r"(?i:'.*|^\s*rem\b.*)"),("keyword",r"(?i:\b(?:imports|class|module|sub|function|public|private|shared|dim|as|new|const|for|to|each|in|next|if|then|else|elseif|end|select|case|do|while|loop|try|catch|finally|throw|return|exit|byval|byref|integer|string|boolean|nothing|set|call|not|and|or)\b)"),STRING,NUMBER,BOOL,OP]),
    "vhdl" => Rules::new(C, &[
        ("comment", r"--.*"), ("string", r#""(?:[^"]|"")*"|'[^'\r\n]'"#),
        ("attribute", r"'[A-Za-z_]\w*"), ("number", r"\b[0-9][0-9_]*#[0-9A-Fa-f_.]+#"),
        ("keyword", r"(?i:\b(?:alias|architecture|array|assert|begin|block|body|case|component|configuration|constant|context|downto|else|elsif|end|entity|exit|for|function|generate|generic|if|impure|in|inout|is|library|loop|map|next|null|of|others|out|package|port|postponed|procedure|process|pure|range|record|report|return|select|severity|signal|then|to|type|units|use|variable|wait|when|while|with)\b)"),
        ("type", r"(?i:\b(?:bit|bit_vector|boolean|integer|natural|positive|real|signed|std_logic|std_logic_vector|string|time|unsigned)\b)"),
        BOOL, NUMBER, OP]),
    "xml" => Rules::new(XML,&[("preproc",r"<\?[^?]*\?>|<!DOCTYPE[^>]*>"),("string",r"<!\[CDATA\[.*?\]\]>"),TAG,ATTR,STRING,("constant",r"&[#\w]+;")]),
}
