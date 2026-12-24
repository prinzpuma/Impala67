//! Wortlisten je Sprache (Stand highlight.js 11.12, wie in der PWA): Schlüsselwörter samt Typen,
//! Konstanten und eingebaute Namen, durch Leerzeichen getrennt.

pub(crate) struct Words {
    pub keywords: &'static str,
    pub constants: &'static str,
    pub builtins: &'static str,
}

pub(crate) const BASH: Words = Words {
    keywords: "case coproc do done elif else esac fi for function if in select then time until while",
    constants: "false true",
    builtins: "alias arch autoload b2sum base32 base64 basename bg bind bindkey break builtin bye caller cap cat cd chcon \
        chdir chgrp chmod chown chroot cksum clone comm command comparguments compcall compctl compdescribe \
        compfiles compgroups compquote comptags comptry compvalues continue cp csplit cut date dd declare df dir \
        dircolors dirname dirs disable disown du echo echotc echoti emulate enable env eval exec exit expand export \
        expr factor fc fg float fmt fold functions getcap getln getopts groups hash head help history hostid id \
        integer jobs join kill let limit link ln local log logname logout ls mapfile md5sum mkdir mkfifo mknod \
        mktemp mv nice nl noglob nohup nproc numfmt od paste pathchk pinky popd pr print printenv printf ptx pushd \
        pushln pwd read readarray readlink readonly realpath rehash return rm rmdir runcon sched seq set setcap \
        setopt sha1sum sha224sum sha256sum sha384sum sha512sum shift shopt shred shuf sleep sort source split stat \
        stdbuf stty sudo sum suspend sync tac tail tee test timeout times touch tr trap truncate tsort tty ttyctl \
        type typeset ulimit umask unalias uname unexpand unfunction unhash uniq unlimit unlink unset unsetopt uptime \
        users vared vdir wait wc whence where which who whoami yes zcompile zformat zftp zle zmodload zparseopts \
        zprof zpty zregexparse zsocket zstyle ztcp",
};

pub(crate) const C: Words = Words {
    keywords: "_Alignas _Alignof _Atomic _BitInt _Bool _Complex _Decimal128 _Decimal128x _Decimal32 _Decimal64 _Decimal64x \
        _Decimal96 _Float128 _Float128x _Float16 _Float32 _Float32x _Float64 _Float64x _Generic _Imaginary _Noreturn \
        _Pragma _Static_assert _Thread_local alignas alignof asm auto bool break case char complex const constexpr \
        continue default do double else enum extern float for fortran goto if imaginary inline int long noreturn \
        register restrict return short signed sizeof static static_assert struct switch thread_local typedef typeof \
        typeof_unqual union unsigned void volatile while",
    constants: "NULL false true",
    builtins: "abort abs acos array asin atan atan2 auto_ptr bitset calloc ceil cerr cin clog cos cosh cout deque endl exit \
        exp fabs floor fmod fprintf fputs free frexp fscanf future initializer_list isalnum isalpha iscntrl isdigit \
        isgraph islower isprint ispunct isspace istringstream isupper isxdigit labs ldexp list log log10 make_pair \
        malloc map memchr memcmp memcpy memset modf multimap multiset ostringstream pair pow printf priority_queue \
        putchar puts queue realloc scanf set shared_ptr sin sinh snprintf sprintf sqrt sscanf stack std stderr stdin \
        stdout strcat strchr strcmp strcpy strcspn string stringstream strlen strncat strncmp strncpy strpbrk \
        strrchr strspn strstr tan tanh terminate tolower toupper unique_ptr unordered_map unordered_multimap \
        unordered_multiset unordered_set vector vfprintf vprintf vsprintf wstring",
};

pub(crate) const CPP: Words = Words {
    keywords: "alignas alignof and and_eq asm atomic_cancel atomic_commit atomic_noexcept auto bitand bitor bool break case \
        catch char char16_t char32_t char8_t class co_await co_return co_yield compl concept const const_cast \
        consteval constexpr constinit continue decltype default delete do double dynamic_cast else enum explicit \
        export extern final float for friend goto if import inline int long module mutable namespace new noexcept \
        not not_eq operator or or_eq override private protected public reflexpr register reinterpret_cast requires \
        return short signed sizeof static static_assert static_cast struct switch synchronized template this \
        thread_local throw transaction_safe transaction_safe_dynamic try typedef typeid typename union unsigned \
        using virtual void volatile wchar_t while xor xor_eq",
    constants: "NULL false nullopt nullptr true",
    builtins: "_Pragma",
};

pub(crate) const CSHARP: Words = Words {
    keywords: "abstract add alias and args as ascending async await base break by case catch class const continue \
        descending do dynamic else equals event explicit extern file finally fixed for foreach from get global goto \
        group if implicit in init interface internal into is join let lock nameof namespace new not notnull on \
        operator or orderby out override params partial private protected public readonly record ref remove required \
        return scoped sealed select set sizeof stackalloc static struct switch this throw try typeof unchecked \
        unmanaged unsafe using value var virtual void volatile when where while with yield",
    constants: "default false null true",
    builtins: "bool byte char decimal delegate double enum float int long nint nuint object sbyte short string uint ulong \
        ushort",
};

pub(crate) const GO: Words = Words {
    keywords: "bool break byte case chan complex128 complex64 const continue default defer else error fallthrough float32 \
        float64 for func go goto if import int int16 int32 int64 int8 interface map package range return rune select \
        string struct switch type uint uint16 uint32 uint64 uint8 uintptr var",
    constants: "false iota nil true",
    builtins: "append cap close complex copy delete imag len make new panic print println real recover",
};

pub(crate) const GRAPHQL: Words = Words {
    keywords: "directive enum fragment input interface mutation on query scalar schema subscription type union",
    constants: "false null true",
    builtins: "",
};

pub(crate) const JAVA: Words = Words {
    keywords: "abstract assert boolean break byte case catch char class const continue default do double else enum exports \
        extends final finally float for goto if implements import instanceof int interface long module native new \
        package permits private protected public record requires return sealed short static strictfp switch \
        synchronized throw throws transient try var void volatile when while yield",
    constants: "false null true",
    builtins: "super this",
};

pub(crate) const JAVASCRIPT: Words = Words {
    keywords: "arguments as async await break case catch class console const continue debugger default delete do document \
        else export extends finally for from function global if import in instanceof let localStorage module new of \
        return self sessionStorage static super switch this throw try typeof using var void while window with yield",
    constants: "Infinity NaN false null true undefined",
    builtins: "Array ArrayBuffer AsyncFunction Atomics BigInt BigInt64Array BigUint64Array Boolean DataView Date Error \
        EvalError Float32Array Float64Array Function Generator GeneratorFunction Int16Array Int32Array Int8Array \
        InternalError Intl JSON Map Math Number Object Promise Proxy RangeError ReferenceError Reflect RegExp Set \
        SharedArrayBuffer String Symbol SyntaxError TypeError URIError Uint16Array Uint32Array Uint8Array \
        Uint8ClampedArray WeakMap WeakSet WebAssembly clearInterval clearTimeout decodeURI decodeURIComponent \
        encodeURI encodeURIComponent escape eval exports isFinite isNaN parseFloat parseInt require setInterval \
        setTimeout unescape",
};

pub(crate) const TYPESCRIPT: Words = Words {
    keywords: "abstract arguments as async await break case catch class console const continue debugger declare default \
        delete do document else enum export extends finally for from function global if implements import in \
        instanceof interface let localStorage module namespace new of override private protected public readonly \
        return satisfies self sessionStorage static super switch this throw try type typeof using var void while \
        window with yield",
    constants: "Infinity NaN false null true undefined",
    builtins: "Array ArrayBuffer AsyncFunction Atomics BigInt BigInt64Array BigUint64Array Boolean DataView Date Error \
        EvalError Float32Array Float64Array Function Generator GeneratorFunction Int16Array Int32Array Int8Array \
        InternalError Intl JSON Map Math Number Object Promise Proxy RangeError ReferenceError Reflect RegExp Set \
        SharedArrayBuffer String Symbol SyntaxError TypeError URIError Uint16Array Uint32Array Uint8Array \
        Uint8ClampedArray WeakMap WeakSet WebAssembly any bigint boolean clearInterval clearTimeout decodeURI \
        decodeURIComponent encodeURI encodeURIComponent escape eval exports isFinite isNaN never number object \
        parseFloat parseInt require setInterval setTimeout string symbol unescape unknown",
};

pub(crate) const KOTLIN: Words = Words {
    keywords: "abstract actual annotation as break by catch class companion const constructor continue crossinline data do \
        dynamic else enum expect external final finally for fun get if import in infix init inline inner interface \
        internal is lateinit noinline object open operator out override package private protected public reified \
        return sealed set super suspend tailrec this throw try typealias val var vararg when where while",
    constants: "false null true",
    builtins: "Boolean Byte Char Double Float Int Long Nothing Short Unit Void",
};

pub(crate) const LUA: Words = Words {
    keywords: "and break do else elseif end for function global goto if in local not or repeat return then until while",
    constants: "false nil true",
    builtins: "_ENV _G _VERSION __add __call __concat __div __eq __gc __index __le __len __lt __metatable __mod __mode \
        __mul __newindex __pow __sub __tostring __unm abs acos arg asin assert atan atan2 byte ceil char clock close \
        collectgarbage concat config coroutine cos cosh cpath create date debug deg difftime dofile dump error \
        execute exit exp find floor flush fmod foreach foreachi format frexp getenv getfenv gethook getinfo getlocal \
        getmetatable getn getregistry getupvalue gfind gmatch gsub huge input insert io ipairs ldexp len lines load \
        loaded loaders loadfile loadlib loadstring log log10 lower match math max maxn min mod modf module next open \
        os output package pairs path pcall pi popen pow preload print rad random randomseed rawequal rawget rawset \
        read remove rename rep require resume reverse running seeall select self setfenv sethook setlocal setlocale \
        setmetatable setn setupvalue sin sinh sort sqrt status stderr stdin stdout string sub table tan tanh time \
        tmpfile tmpname tonumber tostring traceback type unpack upper wrap write xpcall yield",
};

pub(crate) const MAKEFILE: Words = Words {
    keywords: "-include .PHONY define else endef endif export ifdef ifeq ifndef ifneq include override private sinclude \
        undefine unexport vpath",
    constants: "",
    builtins: "",
};

pub(crate) const OBJECTIVEC: Words = Words {
    keywords: "@autoreleasepool @catch @class @compatibility_alias @defs @dynamic @encode @end @finally @implementation \
        @import @interface @optional @package @private @property @protected @protocol @public @required @selector \
        @synchronized @synthesize @throw @try BOOL IBAction IBOutlet NS_ASSUME_NONNULL_BEGIN NS_ASSUME_NONNULL_END \
        NS_AVAILABLE NS_DEPRECATED NS_DESIGNATED_INITIALIZER NS_DURING NS_ENDHANDLER NS_ENUM NS_HANDLER NS_INLINE \
        NS_OPTIONS NS_REFINED_FOR_SWIFT NS_REQUIRES_SUPER NS_RETURNS_INNER_POINTER NS_SWIFT_NAME NS_SWIFT_NOTHROW \
        NS_SWIFT_UNAVAILABLE NS_UNAVAILABLE NS_VALUERETURN NS_VOIDRETURN _Bool _Nonnull _Null_unspecified _Nullable \
        __FUNCTION__ __PRETTY_FUNCTION__ __attribute__ __autoreleasing __block __bridge __bridge_retain \
        __bridge_retained __bridge_transfer __contravariant __covariant __kindof __strong __weak asm assign bool \
        break bycopy byref case char class const continue copy default do double else enum explicit export extern \
        float for getter goto id if in inline inout instancetype int long mutable nonatomic nonnull null_resettable \
        null_unspecified nullable oneway out readonly readwrite register retain return self setter short signed \
        sizeof static strong struct super switch this typedef typename typeof unichar union unsafe_unretained \
        unsigned void volatile wchar_t weak while",
    constants: "FALSE NO NULL TRUE YES false nil true",
    builtins: "dispatch_async dispatch_once dispatch_once_t dispatch_queue_t dispatch_sync",
};

pub(crate) const PERL: Words = Words {
    keywords: "abs accept alarm and atan2 bind binmode bless break caller chdir chmod chomp chop chown chr chroot class \
        close closedir connect continue cos crypt dbmclose dbmopen defined delete die do dump each else elsif \
        endgrent endhostent endnetent endprotoent endpwent endservent eof eval exec exists exit exp fcntl field \
        fileno flock for foreach fork format formline getc getgrent getgrgid getgrnam gethostbyaddr gethostbyname \
        gethostent getlogin getnetbyaddr getnetbyname getnetent getpeername getpgrp getpriority getprotobyname \
        getprotobynumber getprotoent getpwent getpwnam getpwuid getservbyname getservbyport getservent getsockname \
        getsockopt given glob gmtime goto grep gt hex if index int ioctl join keys kill last lc lcfirst length link \
        listen local localtime log lstat lt ma map method mkdir msgctl msgget msgrcv msgsnd my ne next no not oct \
        open opendir or ord our pack package pipe pop pos print printf prototype push q qq quotemeta qw qx rand read \
        readdir readline readlink readpipe recv redo ref rename require reset return reverse rewinddir rindex rmdir \
        say scalar seek seekdir select semctl semget semop send setgrent sethostent setnetent setpgrp setpriority \
        setprotoent setpwent setservent setsockopt shift shmctl shmget shmread shmwrite shutdown sin sleep socket \
        socketpair sort splice split sprintf sqrt srand stat state study sub substr symlink syscall sysopen sysread \
        sysseek system syswrite tell telldir tie tied time times tr truncate uc ucfirst umask undef unless unlink \
        unpack unshift untie until use utime values vec wait waitpid wantarray warn when while write x xor y",
    constants: "",
    builtins: "",
};

pub(crate) const PHP: Words = Words {
    keywords: "__CLASS__ __COMPILER_HALT_OFFSET__ __DIR__ __FILE__ __FUNCTION__ __LINE__ __METHOD__ __NAMESPACE__ __TRAIT__ \
        abstract and array as binary bool boolean break callable case catch class clone const continue declare \
        default die do double echo else elseif empty enddeclare endfor endforeach endif endswitch endwhile enum eval \
        exit extends final finally float fn for foreach from function global goto if implements include include_once \
        instanceof insteadof int integer interface isset iterable list match mixed namespace never new object or \
        print private protected public readonly real require require_once return string switch throw trait try unset \
        use var void while xor yield",
    constants: "FALSE NULL TRUE false null true",
    builtins: "AppendIterator ArgumentCountError ArithmeticError ArrayAccess ArrayIterator ArrayObject AssertionError \
        BackedEnum BadFunctionCallException BadMethodCallException CachingIterator CallbackFilterIterator Closure \
        CompileError Countable Directory DirectoryIterator DivisionByZeroError DomainException EmptyIterator Error \
        ErrorException Exception Fiber FilesystemIterator FilterIterator Generator GlobIterator InfiniteIterator \
        InvalidArgumentException Iterator IteratorAggregate IteratorIterator LengthException LimitIterator \
        LogicException MultipleIterator NoRewindIterator OutOfBoundsException OutOfRangeException OuterIterator \
        OverflowException ParentIterator ParseError RangeException RecursiveArrayIterator RecursiveCachingIterator \
        RecursiveCallbackFilterIterator RecursiveDirectoryIterator RecursiveFilterIterator RecursiveIterator \
        RecursiveIteratorIterator RecursiveRegexIterator RecursiveTreeIterator RegexIterator RuntimeException \
        SeekableIterator Serializable SplDoublyLinkedList SplFileInfo SplFileObject SplFixedArray SplHeap SplMaxHeap \
        SplMinHeap SplObjectStorage SplObserver SplPriorityQueue SplQueue SplStack SplSubject SplTempFileObject \
        Stringable Throwable Traversable TypeError UnderflowException UnexpectedValueException UnhandledMatchError \
        UnitEnum WeakMap WeakReference __PHP_Incomplete_Class parent php_user_filter self static stdClass",
};

pub(crate) const PYTHON: Words = Words {
    keywords: "Any Callable Coroutine Dict Generic List Literal Optional Sequence Set Tuple Type Union and as assert async \
        await break case class continue def del elif else except finally for from global if import in is lambda lazy \
        match nonlocal not or pass raise return self try while with yield",
    constants: "Ellipsis False None NotImplemented True __debug__",
    builtins: "__import__ abs aiter all anext any ascii bin bool breakpoint bytearray bytes callable chr classmethod \
        compile complex delattr dict dir divmod enumerate eval exec filter float format frozendict frozenset getattr \
        globals hasattr hash help hex id input int isinstance issubclass iter len list locals map max memoryview min \
        next object oct open ord pow print property range repr reversed round sentinel set setattr slice sorted \
        staticmethod str sum super tuple type vars zip",
};

pub(crate) const R: Words = Words {
    keywords: "break else for function if in next repeat while",
    constants: "FALSE Inf NA NA_character_ NA_complex_ NA_integer_ NA_real_ NULL NaN TRUE",
    builtins: "Arg Conj F Im LETTERS Mod Re T UseMethod abs acos acosh all any anyNA as.call as.character as.complex \
        as.double as.environment as.integer as.logical as.null.default as.numeric as.raw asin asinh atan atanh attr \
        attributes baseenv browser c call ceiling class cos cosh cospi cummax cummin cumprod cumsum digamma dim \
        dimnames emptyenv exp expression floor forceAndCall gamma gc.time globalenv interactive invisible is.array \
        is.atomic is.call is.character is.complex is.double is.environment is.expression is.finite is.function \
        is.infinite is.integer is.language is.list is.logical is.matrix is.na is.name is.nan is.null is.numeric \
        is.object is.pairlist is.raw is.recursive is.single is.symbol lazyLoadDBfetch length letters lgamma list log \
        max min missing month.abb month.name names nargs nzchar oldClass on.exit pi pos.to.env proc.time prod quote \
        range rep retracemem return round seq.int seq_along seq_len sign signif sin sinh sinpi sqrt standardGeneric \
        substitute sum switch tan tanh tanpi tracemem trigamma trunc unclass untracemem xtfrm",
};

pub(crate) const RUBY: Words = Words {
    keywords: "BEGIN END alias and begin break case class def defined do else elsif end ensure extend for if in include \
        module next not or prepend private protected public raise redo require rescue retry return self super then \
        throw undef unless until when while yield",
    constants: "__ENCODING__ __FILE__ __LINE__ false nil true",
    builtins: "attr_accessor attr_reader attr_writer define_method lambda module_function private_constant proc",
};

pub(crate) const RUST: Words = Words {
    keywords: "Box Option Result Self String Vec abstract as async await become bool box break char const continue crate do \
        dyn else enum extern f128 f16 f32 f64 final fn for i128 i16 i32 i64 i8 if impl in isize let loop macro match \
        mod move mut override priv pub raw ref return self static str struct super trait try type typeof u128 u16 \
        u32 u64 u8 union unsafe unsized use usize virtual where while yield",
    constants: "Err None Ok Some false true",
    builtins: "AsMut AsRef Clone Copy Debug Default DoubleEndedIterator Drop Eq ExactSizeIterator Extend Fn FnMut FnOnce \
        From Into IntoIterator Iterator Ord PartialEq PartialOrd Send Sized SliceConcatExt Sync ToOwned ToString \
        assert! assert_eq! assert_ne! bitflags! bytes! cfg! col! concat! concat_idents! debug_assert! \
        debug_assert_eq! debug_assert_ne! drop env! eprintln! file! format! format_args! include_bytes! include_str! \
        line! local_data_key! macro_rules! module_path! option_env! panic! print! println! select! stringify! try! \
        unimplemented! unreachable! vec! write! writeln!",
};

pub(crate) const SQL: Words = Words {
    keywords: "add all allocate alter and any are array array_max_cardinality as asc asensitive asymmetric at atomic \
        authorization begin begin_frame begin_partition between bigint binary blob boolean both by call called \
        cardinality cascaded case char char_length character character_length check classifier clob close collate \
        collation collect column commit condition connect constraint contains convert copy corresponding create \
        cross cube current current_catalog current_date current_default_transform_group current_path current_role \
        current_row current_schema current_time current_timestamp current_transform_group_for_type current_user \
        cursor cycle date day deallocate dec decfloat decimal declare default define delete desc describe \
        deterministic disconnect distinct double drop dynamic each else empty end end-exec end_frame end_partition \
        equals escape every except exec execute exists external fetch filter final first float for foreign frame_row \
        free from full function fusion get global grant group grouping groups having hold hour identity in indicator \
        initial inner inout insensitive insert int integer intersect intersection interval into is join key language \
        large last lateral leading left like like_regex limit local localtime localtimestamp match match_number \
        match_recognize matches member merge method minute modifies module month multiset national natural nchar \
        nclob new no none normalize not null numeric occurrences_regex octet_length of offset old omit on one only \
        open or order out outer over overlaps overlay parameter partition pattern per percent period portion \
        precedes precision prepare primary procedure ptf range reads real recursive ref references referencing \
        release result return returns revoke right rollback rollup row rows running savepoint scope scroll search \
        second seek select sensitive session_user set show similar skip smallint some specific specifictype sql \
        sqlexception sqlstate sqlwarning start static submultiset subset succeeds symmetric system system_time \
        system_user table tablesample then time timestamp timezone_hour timezone_minute to trailing translation \
        trigger truncate uescape union unique update user using value values varbinary varchar varying versioning \
        view when whenever where window with within without year",
    constants: "false true unknown",
    builtins: "",
};

pub(crate) const SWIFT: Words = Words {
    keywords: "#colorLiteral #column #dsohandle #else #elseif #endif #error #file #fileID #fileLiteral #filePath #function \
        #if #imageLiteral #keyPath #line #selector #sourceLocation #warning _ actor any as associatedtype async \
        await borrowing break case catch class consume consuming continue convenience copy default defer deinit \
        didSet distributed do dynamic each else enum extension fallthrough fileprivate final for func get guard if \
        import in indirect infix inout internal is isolated lazy let macro mutating nonisolated nonmutating open \
        operator optional override package postfix precedencegroup prefix private protocol public repeat required \
        rethrows return set some static struct subscript super switch throw throws try typealias unowned var weak \
        where while willSet",
    constants: "false nil true",
    builtins: "abs assert debugPrint dump fatalError max min precondition print readLine sequence stride swap zip",
};

pub(crate) const VBNET: Words = Words {
    keywords: "addhandler aggregate alias ansi as assembly async auto binary boolean by byref byte byval call case catch \
        char class compare const continue custom date decimal declare default delegate dim distinct do double each \
        else elseif end enum equals erase error event exit explicit finally for friend from function get global goto \
        group handles if implements imports in inherits integer interface into iterator join key let lib long loop \
        me mid module mustinherit mustoverride mybase myclass namespace narrowing new next notinheritable \
        notoverridable object of off on operator option optional order overloads overridable overrides paramarray \
        partial preserve private property protected public raiseevent readonly redim removehandler resume return \
        sbyte select set shadows shared short single skip static step stop strict string structure sub synclock take \
        text then throw to try uinteger ulong unicode until ushort using when where while widening with withevents \
        writeonly yield",
    constants: "false nothing true",
    builtins: "addressof and andalso await cbool cbyte cchar cdate cdbl cdec cint clng cobj csbyte cshort csng cstr cuint \
        culng cushort directcast gettype getxmlnamespace is isfalse isnot istrue like mod nameof not or orelse \
        trycast typeof xor",
};
