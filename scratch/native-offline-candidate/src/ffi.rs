//! Sole approved unsafe boundary. ABI declarations are scoped to OpenSSL3.5.9
//! C headers on qualified Linux targets. No default-context handle is exposed.
#![allow(unsafe_code)]
use crate::custody::{Backend, Cipher, Error, KeyMode, PreparedCiphers, implicit_valid};
use crate::public_key_der::PublicKeyDer;
use crate::server_hash::{ServerHash, format_signed_sha1};
use std::{
    ffi::{c_char, c_int, c_uint, c_ulong, c_void},
    marker::PhantomData,
    ptr,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

// SAFETY/ABI: opaque OpenSSL types are used only as pointers; no opaque native
// layout is assumed. OSSL_PARAM is the five-field repr(C) public core.h layout.
type Handle = c_void;
#[repr(C)]
struct Param {
    key: *const c_char,
    data_type: c_uint,
    data: *mut c_void,
    data_size: usize,
    return_size: usize,
}
impl Param {
    fn end() -> Self {
        Self {
            key: ptr::null(),
            data_type: 0,
            data: ptr::null_mut(),
            data_size: 0,
            return_size: 0,
        }
    }
    fn unsigned(name: &'static std::ffi::CStr, value: &mut c_uint) -> Self {
        Self {
            key: name.as_ptr(),
            data_type: 2,
            data: ptr::from_mut(value).cast(),
            data_size: std::mem::size_of::<c_uint>(),
            return_size: usize::MAX,
        }
    }
    fn text(name: &'static std::ffi::CStr, value: &'static std::ffi::CStr) -> Self {
        Self {
            key: name.as_ptr(),
            data_type: 4,
            data: value.as_ptr().cast_mut().cast(),
            data_size: value.to_bytes().len(),
            return_size: usize::MAX,
        }
    }
}
// SAFETY/ABI: these signatures reproduce public declarations, not implementation.
// uint64_t initialization flags use u64; size_t uses usize; C int/uint/ulong use
// std::ffi target types. Every foreign pointer/operation remains private here.
unsafe extern "C" {
    fn ERR_clear_error();
    fn EVP_MD_fetch(
        ctx: *mut Handle,
        name: *const c_char,
        properties: *const c_char,
    ) -> *mut Handle;
    fn EVP_MD_free(md: *mut Handle);
    fn EVP_MD_get0_provider(md: *const Handle) -> *const Handle;
    fn EVP_MD_get_size(md: *const Handle) -> c_int;
    fn EVP_MD_CTX_new() -> *mut Handle;
    fn EVP_MD_CTX_free(ctx: *mut Handle);
    fn EVP_MD_CTX_get0_md(ctx: *const Handle) -> *const Handle;
    fn EVP_DigestInit_ex2(ctx: *mut Handle, md: *const Handle, params: *const Param) -> c_int;
    fn EVP_DigestUpdate(ctx: *mut Handle, data: *const c_void, length: usize) -> c_int;
    fn EVP_DigestFinal_ex(ctx: *mut Handle, output: *mut u8, length: *mut c_uint) -> c_int;
    fn OPENSSL_init_crypto(options: u64, settings: *const Handle) -> c_int;
    fn OpenSSL_version_num() -> c_ulong;
    fn OSSL_LIB_CTX_new() -> *mut Handle;
    fn OSSL_LIB_CTX_free(ctx: *mut Handle);
    fn OPENSSL_thread_stop_ex(ctx: *mut Handle);
    fn OSSL_PROVIDER_load(ctx: *mut Handle, name: *const c_char) -> *mut Handle;
    fn OSSL_PROVIDER_unload(provider: *mut Handle) -> c_int;
    fn EVP_RAND_fetch(
        ctx: *mut Handle,
        name: *const c_char,
        properties: *const c_char,
    ) -> *mut Handle;
    fn EVP_RAND_free(rand: *mut Handle);
    fn EVP_RAND_get0_provider(rand: *const Handle) -> *const Handle;
    fn EVP_RAND_CTX_new(rand: *mut Handle, parent: *mut Handle) -> *mut Handle;
    fn EVP_RAND_CTX_free(ctx: *mut Handle);
    fn EVP_RAND_CTX_set_params(ctx: *mut Handle, params: *const Param) -> c_int;
    fn EVP_RAND_instantiate(
        ctx: *mut Handle,
        strength: c_uint,
        prediction: c_int,
        personal: *const u8,
        length: usize,
        params: *const Param,
    ) -> c_int;
    fn EVP_RAND_generate(
        ctx: *mut Handle,
        out: *mut u8,
        length: usize,
        strength: c_uint,
        prediction: c_int,
        additional: *const u8,
        additional_length: usize,
    ) -> c_int;
    fn RAND_set1_random_provider(ctx: *mut Handle, provider: *mut Handle) -> c_int;
    fn RAND_set0_public(ctx: *mut Handle, rand: *mut Handle) -> c_int;
    fn RAND_set0_private(ctx: *mut Handle, rand: *mut Handle) -> c_int;
    fn RAND_get0_public(ctx: *mut Handle) -> *mut Handle;
    fn RAND_get0_private(ctx: *mut Handle) -> *mut Handle;
    fn RAND_get_rand_method() -> *const Handle;
    fn RAND_OpenSSL() -> *const Handle;
    fn EVP_PKEY_CTX_new_from_name(
        ctx: *mut Handle,
        name: *const c_char,
        properties: *const c_char,
    ) -> *mut Handle;
    fn EVP_PKEY_CTX_new_from_pkey(
        ctx: *mut Handle,
        key: *mut Handle,
        properties: *const c_char,
    ) -> *mut Handle;
    fn EVP_PKEY_CTX_free(ctx: *mut Handle);
    fn EVP_PKEY_CTX_get0_provider(ctx: *const Handle) -> *const Handle;
    fn EVP_PKEY_keygen_init(ctx: *mut Handle) -> c_int;
    fn EVP_PKEY_CTX_set_params(ctx: *mut Handle, params: *const Param) -> c_int;
    fn EVP_PKEY_generate(ctx: *mut Handle, key: *mut *mut Handle) -> c_int;
    fn EVP_PKEY_get0_provider(key: *const Handle) -> *const Handle;
    fn EVP_PKEY_get_bits(key: *const Handle) -> c_int;
    fn EVP_PKEY_get_bn_param(
        key: *const Handle,
        name: *const c_char,
        bn: *mut *mut Handle,
    ) -> c_int;
    fn BN_num_bits(bn: *const Handle) -> c_int;
    fn BN_is_negative(bn: *const Handle) -> c_int;
    fn BN_bn2bin(bn: *const Handle, out: *mut u8) -> c_int;
    fn BN_free(bn: *mut Handle);
    fn EVP_PKEY_free(key: *mut Handle);
    fn EVP_PKEY_decrypt_init(ctx: *mut Handle) -> c_int;
    #[cfg(test)]
    fn EVP_PKEY_encrypt_init(ctx: *mut Handle) -> c_int;
    #[cfg(test)]
    fn EVP_PKEY_encrypt(
        ctx: *mut Handle,
        out: *mut u8,
        length: *mut usize,
        input: *const u8,
        input_length: usize,
    ) -> c_int;
    fn EVP_PKEY_CTX_set_rsa_padding(ctx: *mut Handle, padding: c_int) -> c_int;
    fn EVP_PKEY_CTX_gettable_params(ctx: *const Handle) -> *const Param;
    fn OSSL_PARAM_locate_const(params: *const Param, key: *const c_char) -> *const Param;
    fn EVP_PKEY_CTX_get_params(ctx: *mut Handle, params: *mut Param) -> c_int;
    fn EVP_PKEY_decrypt(
        ctx: *mut Handle,
        out: *mut u8,
        length: *mut usize,
        input: *const u8,
        input_length: usize,
    ) -> c_int;
    fn CRYPTO_memcmp(a: *const c_void, b: *const c_void, length: usize) -> c_int;
    fn EVP_CIPHER_fetch(
        ctx: *mut Handle,
        name: *const c_char,
        properties: *const c_char,
    ) -> *mut Handle;
    fn EVP_CIPHER_get0_provider(cipher: *const Handle) -> *const Handle;
    fn EVP_CIPHER_get_block_size(cipher: *const Handle) -> c_int;
    fn EVP_CIPHER_get_key_length(cipher: *const Handle) -> c_int;
    fn EVP_CIPHER_get_iv_length(cipher: *const Handle) -> c_int;
    fn EVP_CIPHER_free(cipher: *mut Handle);
    fn EVP_CIPHER_CTX_new() -> *mut Handle;
    fn EVP_CIPHER_CTX_free(ctx: *mut Handle);
    fn EVP_CipherInit_ex2(
        ctx: *mut Handle,
        cipher: *const Handle,
        key: *const u8,
        iv: *const u8,
        encrypt: c_int,
        params: *const Param,
    ) -> c_int;
    fn EVP_CIPHER_CTX_set_padding(ctx: *mut Handle, padding: c_int) -> c_int;
    fn EVP_CipherUpdate(
        ctx: *mut Handle,
        out: *mut u8,
        length: *mut c_int,
        input: *const u8,
        input_length: c_int,
    ) -> c_int;
}
const QUERY: &std::ffi::CStr = c"provider=default";
static STARTED: AtomicBool = AtomicBool::new(false);

// Private destructive thread-local error custody, not preservation via marks.
// Only construct after our successful NO_LOAD_CONFIG init. The receiver owns
// this worker's entire error queue; competing foreign users are not supported.
pub(crate) struct ErrorFrame(PhantomData<Rc<()>>);
impl ErrorFrame {
    fn new() -> Self {
        // SAFETY: pinned void(void) API; current qualified worker thread only.
        unsafe { ERR_clear_error() };
        Self(PhantomData)
    }
}
impl Drop for ErrorFrame {
    fn drop(&mut self) {
        // SAFETY: same initialized, exclusively owned worker-thread error queue.
        unsafe { ERR_clear_error() };
    }
}

struct Random(*mut Handle);
impl Drop for Random {
    fn drop(&mut self) {
        // SAFETY: this owner frees exactly its still-owned non-null RAND_CTX. Parent
        // contexts outlive children; successful set0 transfers clear this pointer.
        if !self.0.is_null() {
            unsafe { EVP_RAND_CTX_free(self.0) }
        }
    }
}
struct Context {
    ctx: *mut Handle,
    provider: *mut Handle,
    seed: Option<Random>,
    public: *mut Handle,
    private: *mut Handle,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: all keys/operations/ciphers retain this Rc, so none survives final
        // drop. set0(NULL) releases transferred children before the owned seed; the
        // parent then provider then libctx are destroyed. Drop never calls get0,
        // avoiding implicit RNG recreation. Nulls represent partial construction.
        unsafe {
            if !self.ctx.is_null() {
                let public_ok =
                    self.public.is_null() || RAND_set0_public(self.ctx, ptr::null_mut()) == 1;
                let private_ok =
                    self.private.is_null() || RAND_set0_private(self.ctx, ptr::null_mut()) == 1;
                if !public_ok || !private_ok {
                    // Cleanup cannot safely free a parent of a still-owned child.
                    // Leak this one worker's bounded chain on abnormal detach failure
                    // instead of risking use-after-free. No reuse/new worker allowed.
                    if let Some(seed) = self.seed.take() {
                        std::mem::forget(seed);
                    }
                    return;
                }
                // All retained operations are gone; release this thread's remaining
                // libctx-associated native locals before destroying the libctx.
                OPENSSL_thread_stop_ex(self.ctx);
            }
            self.seed = None;
            if !self.provider.is_null() {
                let _ = OSSL_PROVIDER_unload(self.provider);
            }
            if !self.ctx.is_null() {
                OSSL_LIB_CTX_free(self.ctx);
            }
        }
    }
}
impl Context {
    fn new() -> Result<Rc<Self>, Error> {
        if STARTED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(Error::Unavailable);
        }
        // SAFETY: FIRST native call in this module, before even version access.
        // This cannot detect prior initialization by foreign code. Receiver must
        // establish a fresh controlled worker with no concurrent native callers.
        if unsafe { OPENSSL_init_crypto(0x80, ptr::null()) } != 1 {
            return Err(Error::Unavailable);
        }
        let _errors = ErrorFrame::new();
        // SAFETY: version accessor after explicit no-config initialization.
        if unsafe { OpenSSL_version_num() } != 0x30500090 {
            return Err(Error::Unavailable);
        }
        // SAFETY: owning new libctx, no borrowed/default context substitution.
        let mut owner = Self {
            ctx: unsafe { OSSL_LIB_CTX_new() },
            provider: ptr::null_mut(),
            seed: None,
            public: ptr::null_mut(),
            private: ptr::null_mut(),
            _thread: PhantomData,
        };
        if owner.ctx.is_null() {
            return Err(Error::Unavailable);
        }
        // SAFETY: ctx live; literal names NUL-terminated and provider owned until
        // final Context drop. Explicitly remove random-provider override before
        // installing our DRBGs; deprecated legacy method must be the built-in.
        unsafe {
            owner.provider = OSSL_PROVIDER_load(owner.ctx, c"default".as_ptr());
            if owner.provider.is_null()
                || RAND_set1_random_provider(owner.ctx, ptr::null_mut()) != 1
                || RAND_get_rand_method() != RAND_OpenSSL()
            {
                return Err(Error::Unavailable);
            }
        }
        owner.seed = Some(owner.random(c"SEED-SRC", ptr::null_mut())?);
        let seed = match owner.seed.as_ref() {
            Some(seed) => seed.0,
            None => return Err(Error::Unavailable),
        };
        let mut public = owner.random(c"CTR-DRBG", seed)?;
        let mut private = owner.random(c"CTR-DRBG", seed)?;
        // SAFETY: initialized children are owned until each successful set0.
        // On success native threadlocal owns child; raw identity is borrowed and
        // no second Rust owner frees it. Partial successes clean via Context.
        unsafe {
            if RAND_set0_public(owner.ctx, public.0) != 1 {
                return Err(Error::Unavailable);
            }
            owner.public = public.0;
            public.0 = ptr::null_mut();
            if RAND_set0_private(owner.ctx, private.0) != 1 {
                return Err(Error::Unavailable);
            }
            owner.private = private.0;
            private.0 = ptr::null_mut();
        }
        owner.check_random()?;
        Ok(Rc::new(owner))
    }
    fn random(&self, name: &std::ffi::CStr, parent: *mut Handle) -> Result<Random, Error> {
        // SAFETY: fetch on owned libctx with mandatory provider property. A new
        // context owns a method reference; free our fetched reference once new
        // succeeds/fails. Provider check is on actual fetched method.
        let method = unsafe { EVP_RAND_fetch(self.ctx, name.as_ptr(), QUERY.as_ptr()) };
        if method.is_null() {
            return Err(Error::Unavailable);
        }
        let valid = unsafe { EVP_RAND_get0_provider(method) } == self.provider;
        let raw = if valid {
            unsafe { EVP_RAND_CTX_new(method, parent) }
        } else {
            ptr::null_mut()
        };
        unsafe { EVP_RAND_free(method) };
        if raw.is_null() {
            return Err(Error::Unavailable);
        }
        let owner = Random(raw);
        if !parent.is_null() {
            let params = [
                Param::text(c"cipher", c"AES-256-CTR"),
                Param::text(c"properties", QUERY),
                Param::end(),
            ];
            // SAFETY: all strings and param array outlive synchronous setter.
            if unsafe { EVP_RAND_CTX_set_params(raw, params.as_ptr()) } != 1 {
                return Err(Error::Unavailable);
            }
        }
        // SAFETY: context and parent live, no personal/additional buffer. Fixed
        // strength256, not a caller-controlled random algorithm/parameter API.
        if unsafe { EVP_RAND_instantiate(raw, 256, 0, ptr::null(), 0, ptr::null()) } != 1 {
            return Err(Error::Unavailable);
        }
        Ok(owner)
    }
    fn check_random(&self) -> Result<(), Error> {
        // SAFETY: successful set0 guarantees non-null stored children, so get0
        // borrows rather than creates. Compare exact owned-chain identities and
        // legacy method selection before each operation; exclusivity is required.
        let valid = unsafe {
            RAND_get0_public(self.ctx) == self.public
                && RAND_get0_private(self.ctx) == self.private
                && RAND_get_rand_method() == RAND_OpenSSL()
        };
        if valid {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
}
struct Operation {
    raw: *mut Handle,
    context: Rc<Context>,
}
impl Drop for Operation {
    fn drop(&mut self) {
        // SAFETY: owned PKEY_CTX destroyed once before retained Context field drops.
        if !self.raw.is_null() {
            unsafe { EVP_PKEY_CTX_free(self.raw) }
        }
    }
}
struct Key {
    raw: *mut Handle,
    context: Rc<Context>,
}
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: owned PKEY destroyed once before retained Context field drops.
        if !self.raw.is_null() {
            unsafe { EVP_PKEY_free(self.raw) }
        }
    }
}
impl Key {
    fn new(context: Rc<Context>, mode: KeyMode) -> Result<Self, Error> {
        context.check_random()?;
        // SAFETY: live libctx/literal query, returned operation owned by RAII.
        let op = Operation {
            raw: unsafe {
                EVP_PKEY_CTX_new_from_name(context.ctx, c"RSA".as_ptr(), QUERY.as_ptr())
            },
            context: context.clone(),
        };
        if op.raw.is_null() {
            return Err(Error::Unavailable);
        }
        let mut bits = match mode {
            KeyMode::LegacyLogin1024 => 1024,
            KeyMode::OfflineFixture2048 => 2048,
        };
        let params = [Param::unsigned(c"bits", &mut bits), Param::end()];
        // SAFETY: initializer precedes actual operation-provider check; fixed
        // params setter cannot outlive stack values. No legacy RSA constructor.
        unsafe {
            if EVP_PKEY_keygen_init(op.raw) != 1
                || EVP_PKEY_CTX_set_params(op.raw, params.as_ptr()) != 1
                || EVP_PKEY_CTX_get0_provider(op.raw) != context.provider
            {
                return Err(Error::Unavailable);
            }
        }
        let mut key = Self {
            raw: ptr::null_mut(),
            context,
        };
        // SAFETY: key owns any non-null output even when generation fails.
        if unsafe { EVP_PKEY_generate(op.raw, &mut key.raw) } != 1 || key.raw.is_null() {
            return Err(Error::Unavailable);
        }
        // SAFETY: live key. Public modulus-bit and exponent checks do not export
        // private parameters; any allocated BN is freed on both outcomes.
        let mut exponent = ptr::null_mut();
        let qualified = unsafe {
            let ok = EVP_PKEY_get_bits(key.raw) == bits as c_int
                && EVP_PKEY_get0_provider(key.raw) == key.context.provider
                && EVP_PKEY_get_bn_param(key.raw, c"e".as_ptr(), &mut exponent) == 1;
            let mut bytes = [0_u8; 3];
            // Positive17-bit exponent has exactly3 magnitude bytes. Check this
            // before BN_bn2bin; its fixed output needs no BN_ULONG layout guess.
            let matches = ok
                && !exponent.is_null()
                && BN_is_negative(exponent) == 0
                && BN_num_bits(exponent) == 17
                && BN_bn2bin(exponent, bytes.as_mut_ptr()) == 3
                && bytes == [1, 0, 1];
            if !exponent.is_null() {
                BN_free(exponent);
            }
            matches
        };
        if !qualified {
            return Err(Error::Unavailable);
        }
        Ok(key)
    }
    fn decryptor(&self) -> Result<Operation, Error> {
        self.context.check_random()?;
        // SAFETY: new context holds reference to live owned key, destroyed before
        // it. Initialize PKCS1 padding then attest actual provider and parameter.
        let op = Operation {
            raw: unsafe { EVP_PKEY_CTX_new_from_pkey(self.context.ctx, self.raw, QUERY.as_ptr()) },
            context: self.context.clone(),
        };
        if op.raw.is_null() {
            return Err(Error::Unavailable);
        }
        unsafe {
            if EVP_PKEY_decrypt_init(op.raw) != 1
                || EVP_PKEY_CTX_set_rsa_padding(op.raw, 1) != 1
                || EVP_PKEY_CTX_get0_provider(op.raw) != op.context.provider
            {
                return Err(Error::Unavailable);
            }
        }
        attest_implicit(&op)?;
        Ok(op)
    }
    fn public_der(&self, mode: KeyMode) -> Result<PublicKeyDer, Error> {
        let _errors = ErrorFrame::new();
        let mut modulus = ptr::null_mut();
        let mut bytes = [0_u8; 256];
        let length = match mode {
            KeyMode::LegacyLogin1024 => 128,
            KeyMode::OfflineFixture2048 => 256,
        };
        // SAFETY: n is a public parameter in the live owned key; any allocated
        // BN is freed even on getter failure. Exact positive bit count is checked
        // BEFORE BN_bn2bin, proving the initialized128/256-byte destination size.
        let valid = unsafe {
            let ok = EVP_PKEY_get_bn_param(self.raw, c"n".as_ptr(), &mut modulus) == 1
                && !modulus.is_null()
                && BN_is_negative(modulus) == 0
                && BN_num_bits(modulus) == (length * 8) as c_int
                && BN_bn2bin(modulus, bytes.as_mut_ptr()) == length as c_int;
            if !modulus.is_null() {
                BN_free(modulus);
            }
            ok
        };
        if !valid {
            return Err(Error::Unavailable);
        }
        PublicKeyDer::new(&bytes[..length]).map_err(|_| Error::Unavailable)
    }
}
fn attest_implicit(op: &Operation) -> Result<(), Error> {
    // SAFETY: gettable table and located descriptor are get0 borrowed from the
    // live operation. Never free them. Native table lookup supplies termination.
    let table = unsafe { EVP_PKEY_CTX_gettable_params(op.raw) };
    if table.is_null() {
        return Err(Error::Unavailable);
    }
    let advertised = unsafe { OSSL_PARAM_locate_const(table, c"implicit-rejection".as_ptr()) };
    if advertised.is_null() || unsafe { (*advertised).data_type } != 2 {
        return Err(Error::Unavailable);
    }
    let mut value: c_uint = 0;
    let name = c"implicit-rejection";
    let mut params = [Param::unsigned(name, &mut value), Param::end()];
    let original_data = params[0].data;
    let original_size = params[0].data_size;
    // SAFETY: value is initialized false and aligned c_uint; array/value live
    // through get_params. Success alone is insufficient: sentinel modification,
    // exact returned width and value1 are all required. No policy mutation occurs.
    let status = unsafe { EVP_PKEY_CTX_get_params(op.raw, params.as_mut_ptr()) };
    if !implicit_valid(
        status,
        params[0].data_type,
        params[0].return_size,
        value,
        params[0].key == name.as_ptr()
            && params[0].data == original_data
            && params[0].data_size == original_size,
    ) {
        return Err(Error::Unavailable);
    }
    Ok(())
}
pub(crate) struct Native {
    secret_op: Operation,
    token_op: Operation,
    key: Rc<Key>,
    next_secret: bool,
    modulus: usize,
    request_der: Rc<PublicKeyDer>,
}
pub(crate) struct NativeFactory {
    key: Rc<Key>,
    modulus: usize,
    request_der: Rc<PublicKeyDer>,
}
impl NativeFactory {
    pub(crate) fn new(mode: KeyMode) -> Result<Self, Error> {
        let context = Context::new()?;
        Self::from_context(context, mode)
    }
    fn from_context(context: Rc<Context>, mode: KeyMode) -> Result<Self, Error> {
        let _errors = ErrorFrame::new();
        let key = Rc::new(Key::new(context, mode)?);
        let request_der = Rc::new(key.public_der(mode)?);
        let modulus = match mode {
            KeyMode::LegacyLogin1024 => 128,
            KeyMode::OfflineFixture2048 => 256,
        };
        Ok(Self {
            key,
            modulus,
            request_der,
        })
    }
    pub(crate) fn public_request_key(&self) -> &[u8] {
        self.request_der.as_bytes()
    }
    pub(crate) fn mint(&self) -> Result<(Native, [u8; 4]), Error> {
        let _errors = ErrorFrame::new();
        self.key.context.check_random()?;
        let secret_op = self.key.decryptor()?;
        let token_op = self.key.decryptor()?;
        let mut token = [0; 4];
        // SAFETY: exact owned public child generates fixed 4-byte challenge; no
        // RAND_bytes_ex/default-context/provider-random dispatch is used here.
        if unsafe {
            EVP_RAND_generate(
                self.key.context.public,
                token.as_mut_ptr(),
                4,
                256,
                0,
                ptr::null(),
                0,
            )
        } != 1
        {
            return Err(Error::Unavailable);
        }
        Ok((
            Native {
                secret_op,
                token_op,
                key: self.key.clone(),
                next_secret: true,
                modulus: self.modulus,
                request_der: self.request_der.clone(),
            },
            token,
        ))
    }
}
impl Native {
    pub(crate) fn new(mode: KeyMode) -> Result<(Self, [u8; 4]), Error> {
        let context = Context::new()?;
        Self::from_context(context, mode)
    }
    fn from_context(context: Rc<Context>, mode: KeyMode) -> Result<(Self, [u8; 4]), Error> {
        NativeFactory::from_context(context, mode)?.mint()
    }
    pub(crate) fn public_request_key(&self) -> &[u8] {
        self.request_der.as_bytes()
    }
    pub(crate) fn generate_session_nonce(&self, output: &mut [u8; 16]) -> Result<(), Error> {
        let _errors = ErrorFrame::new();
        let context = &self.key.context;
        context.check_random()?;
        // SAFETY: retained Context owns this exact provider public CTR-DRBG;
        // output is initialized fixed16-byte distinct storage. No global RAND
        // dispatch, new context/provider, additional input or pointer escape.
        let status = unsafe {
            EVP_RAND_generate(
                context.public,
                output.as_mut_ptr(),
                16,
                256,
                0,
                ptr::null(),
                0,
            )
        };
        if status != 1 || context.check_random().is_err() {
            output.fill(0);
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}
impl Backend for Native {
    type Cipher = NativeCipher;
    type Proof = ServerHash;
    type CallFrame = ErrorFrame;
    fn call_frame(&self) -> ErrorFrame {
        ErrorFrame::new()
    }
    fn prepare_pair(&mut self) -> Result<(), Error> {
        let _errors = ErrorFrame::new();
        self.key.context.check_random()?;
        // SAFETY: both operation pointers are initialized owned contexts; only
        // borrowed actual-provider pointers are compared, not freed/exported.
        if unsafe { EVP_PKEY_CTX_get0_provider(self.secret_op.raw) } != self.key.context.provider
            || unsafe { EVP_PKEY_CTX_get0_provider(self.token_op.raw) } != self.key.context.provider
        {
            return Err(Error::Unavailable);
        }
        // SAFETY: both initialized operations and provider remain live. All
        // attestation occurs before either decrypt; no setter mutates policy.
        attest_implicit(&self.secret_op)?;
        attest_implicit(&self.token_op)?;
        Ok(())
    }
    fn decrypt(&mut self, input: &[u8], output: &mut [u8; 256]) -> (bool, usize) {
        let _errors = ErrorFrame::new();
        let op = if self.next_secret {
            &self.secret_op
        } else {
            &self.token_op
        };
        self.next_secret = false;
        let mut length = self.modulus;
        // SAFETY: initialized256-byte output, exact-modulus capacity128/256, structural
        // input128/256 checked in safe paired owner. No null-output length query,
        // no native status/length returned outside private Backend contract.
        let ok = unsafe {
            EVP_PKEY_decrypt(
                op.raw,
                output.as_mut_ptr(),
                &mut length,
                input.as_ptr(),
                input.len(),
            )
        } == 1;
        (ok && length <= self.modulus, length)
    }
    fn token_equal(&self, a: &[u8; 4], b: &[u8; 4]) -> bool {
        let _errors = ErrorFrame::new();
        // SAFETY: both initialized arrays readable for exactly4 bytes. Native
        // primitive content-independence is not a whole Rust/application proof.
        unsafe { CRYPTO_memcmp(a.as_ptr().cast(), b.as_ptr().cast(), 4) == 0 }
    }
    fn ciphers(
        &mut self,
        secret: &[u8; 16],
    ) -> Result<PreparedCiphers<NativeCipher, ServerHash>, Error> {
        let _errors = ErrorFrame::new();
        let proof = login_hash(&self.key.context, secret, self.request_der.as_bytes())?;
        let incoming = NativeCipher::new(self.key.context.clone(), secret, 0)?;
        let outgoing = NativeCipher::new(self.key.context.clone(), secret, 1)?;
        Ok(PreparedCiphers {
            incoming,
            outgoing,
            proof,
        })
    }
}
struct DigestMethod(*mut Handle);
impl Drop for DigestMethod {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: one owned fetched EVP_MD reference, freed after digest ctx.
            unsafe { EVP_MD_free(self.0) };
        }
    }
}
struct DigestContext(*mut Handle);
impl Drop for DigestContext {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: one owned initialized-or-partial MD_CTX, freed exactly once.
            unsafe { EVP_MD_CTX_free(self.0) };
        }
    }
}
fn login_hash(
    context: &Context,
    secret: &[u8; 16],
    request_der: &[u8],
) -> Result<ServerHash, Error> {
    // Production always supplies this exact ordered, immutable request binding.
    let sha1 = digest_segments(context, &[&[], secret, request_der])?;
    format_signed_sha1(&sha1).map_err(|_| Error::Unavailable)
}
// Private finite digest plumbing, not a public arbitrary hashing API. Receiver
// fixtures may supply a published nonsecret primitive vector independently.
fn digest_segments(context: &Context, inputs: &[&[u8]]) -> Result<[u8; 20], Error> {
    if inputs.len() > 3 {
        return Err(Error::Capacity);
    }
    let mut total = 0_usize;
    for input in inputs {
        total = total.checked_add(input.len()).ok_or(Error::Capacity)?;
        if total > 310 {
            return Err(Error::Capacity);
        }
    }
    let _errors = ErrorFrame::new();
    // SAFETY: live owned libctx and static SHA1/default query. No default-context
    // digest shortcut or caller-selected algorithm/provider is exposed.
    let method =
        DigestMethod(unsafe { EVP_MD_fetch(context.ctx, c"SHA1".as_ptr(), QUERY.as_ptr()) });
    if method.0.is_null() {
        return Err(Error::Unavailable);
    }
    // SAFETY: live fetched method; provider borrowed, never freed by this check.
    if unsafe { EVP_MD_get0_provider(method.0) } != context.provider
        || unsafe { EVP_MD_get_size(method.0) } != 20
    {
        return Err(Error::Unavailable);
    }
    // SAFETY: returned MD_CTX is exclusively owned even when init later fails.
    let digest = DigestContext(unsafe { EVP_MD_CTX_new() });
    if digest.0.is_null() {
        return Err(Error::Unavailable);
    }
    // SAFETY: live fetched MD retained through initialization; no custom params.
    if unsafe { EVP_DigestInit_ex2(digest.0, method.0, ptr::null()) } != 1 {
        return Err(Error::Unavailable);
    }
    // SAFETY: initialized digest get0 MD is borrowed until ctx destruction. Check
    // actual active provider/size BEFORE admitting any secret/request bytes.
    let active = unsafe { EVP_MD_CTX_get0_md(digest.0) };
    if active.is_null()
        || unsafe { EVP_MD_get0_provider(active) } != context.provider
        || unsafe { EVP_MD_get_size(active) } != 20
    {
        return Err(Error::Unavailable);
    }
    for input in inputs {
        // SAFETY: input remains initialized/readable for its exact length; empty
        // input has a valid zero-length slice pointer. Digest owns live state.
        if unsafe { EVP_DigestUpdate(digest.0, input.as_ptr().cast(), input.len()) } != 1 {
            return Err(Error::Unavailable);
        }
    }
    let mut raw = [0_u8; 64];
    let mut length: c_uint = 0;
    // SAFETY: EVP_MAX_MD_SIZE64 initialized output. Active SHA1 size20 was checked
    // before updates; exact final length still required before fixed digest copy.
    if unsafe { EVP_DigestFinal_ex(digest.0, raw.as_mut_ptr(), &mut length) } != 1 || length != 20 {
        return Err(Error::Unavailable);
    }
    let mut sha1 = [0_u8; 20];
    sha1.copy_from_slice(&raw[..20]);
    Ok(sha1)
}
pub(crate) struct NativeCipher {
    raw: *mut Handle,
    context: Rc<Context>,
}
impl Drop for NativeCipher {
    fn drop(&mut self) {
        // SAFETY: owned CIPHER_CTX freed once before retained Context field drops.
        if !self.raw.is_null() {
            unsafe { EVP_CIPHER_CTX_free(self.raw) }
        }
    }
}
impl NativeCipher {
    fn new(context: Rc<Context>, secret: &[u8; 16], encrypt: c_int) -> Result<Self, Error> {
        // SAFETY: fetch explicit context/query and attest actual cipher provider.
        let cipher =
            unsafe { EVP_CIPHER_fetch(context.ctx, c"AES-128-CFB8".as_ptr(), QUERY.as_ptr()) };
        if cipher.is_null() {
            return Err(Error::Unavailable);
        }
        let mut owner = Self {
            raw: ptr::null_mut(),
            context,
        };
        // SAFETY: fetched cipher reference remains until initialized context has
        // acquired its reference. Key/IV buffers live through init; padding off.
        let ok = unsafe {
            owner.raw = EVP_CIPHER_CTX_new();
            let valid = !owner.raw.is_null()
                && EVP_CIPHER_get0_provider(cipher) == owner.context.provider
                && EVP_CIPHER_get_block_size(cipher) == 1
                && EVP_CIPHER_get_key_length(cipher) == 16
                && EVP_CIPHER_get_iv_length(cipher) == 16
                && EVP_CipherInit_ex2(
                    owner.raw,
                    cipher,
                    secret.as_ptr(),
                    secret.as_ptr(),
                    encrypt,
                    ptr::null(),
                ) == 1
                && EVP_CIPHER_CTX_set_padding(owner.raw, 0) == 1;
            EVP_CIPHER_free(cipher);
            valid
        };
        if ok {
            Ok(owner)
        } else {
            Err(Error::Unavailable)
        }
    }
}
impl Cipher for NativeCipher {
    fn update(&mut self, input: &[u8], output: &mut [u8]) -> Result<(), Error> {
        let _errors = ErrorFrame::new();
        if input.len() > 4096 || output.len() != input.len() {
            return Err(Error::Rejected);
        }
        let mut length = 0;
        // SAFETY: distinct initialized input/output, <=4096 fits int; CFB8 with
        // padding disabled emits exactly input bytes. Context is not cloned or
        // reset; safe custody calls once per admitted segment, never per write.
        let ok = unsafe {
            EVP_CipherUpdate(
                self.raw,
                output.as_mut_ptr(),
                &mut length,
                input.as_ptr(),
                input.len() as c_int,
            )
        } == 1;
        if ok && usize::try_from(length).ok() == Some(input.len()) {
            Ok(())
        } else {
            Err(Error::Rejected)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn encrypt_fixture(owner: &Native, plain: &[u8]) -> Result<[u8; 256], Error> {
        if plain.len() != 16 && plain.len() != 4 {
            return Err(Error::Rejected);
        }
        owner.key.context.check_random()?;
        // SAFETY: fixture-only public operation on private owned key/context,
        // fixed4/16byte plaintext and initialized exactmodulus output capacity.
        let op = Operation {
            raw: unsafe {
                EVP_PKEY_CTX_new_from_pkey(owner.key.context.ctx, owner.key.raw, QUERY.as_ptr())
            },
            context: owner.key.context.clone(),
        };
        if op.raw.is_null() {
            return Err(Error::Unavailable);
        }
        // SAFETY: operation initialized before provider check; padding fixed1.
        unsafe {
            if EVP_PKEY_encrypt_init(op.raw) != 1
                || EVP_PKEY_CTX_set_rsa_padding(op.raw, 1) != 1
                || EVP_PKEY_CTX_get0_provider(op.raw) != op.context.provider
            {
                return Err(Error::Unavailable);
            }
        }
        let mut output = [0; 256];
        let mut length = owner.modulus;
        // SAFETY: declared capacities and live references; no length-query call,
        // no secret/private key exports or arbitrary public encrypt surface.
        if unsafe {
            EVP_PKEY_encrypt(
                op.raw,
                output.as_mut_ptr(),
                &mut length,
                plain.as_ptr(),
                plain.len(),
            )
        } != 1
            || length != owner.modulus
        {
            return Err(Error::Rejected);
        }
        Ok(output)
    }
    #[test]
    fn qualified_native_worker_pairs_and_retained_cfb8_fixture() -> Result<(), Error> {
        // Executes native code ONLY with feature native + qualified receiver
        // startup. Two modes are explicit; 2048 is not client compatibility.
        let context = Context::new()?;
        // Finite RFC3174 section7.3 abc vector only; no RFC implementation is
        // imported. This checks the digest primitive, not random request binding
        // or application/oracle correctness. Native receiver execution only.
        assert_eq!(
            digest_segments(&context, &[b"abc"])?,
            [
                0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50,
                0xc2, 0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
            ]
        );
        for mode in [KeyMode::LegacyLogin1024, KeyMode::OfflineFixture2048] {
            let (owner, token) = Native::from_context(context.clone(), mode)?;
            let secret = encrypt_fixture(&owner, &[23; 16])?;
            let challenge = encrypt_fixture(&owner, &token)?;
            let n = owner.modulus;
            crate::custody::native_roundtrip_fixture(
                owner,
                mode,
                token,
                &secret[..n],
                &challenge[..n],
            )?;
            let (owner, token) = Native::from_context(context.clone(), mode)?;
            let n = owner.modulus;
            assert!(crate::custody::native_rejection_fixture(
                owner,
                mode,
                token,
                &[0; 256][..n],
                &[1; 256][..n]
            ));
            let factory = NativeFactory::from_context(context.clone(), mode)?;
            let (first_login, first_token) = factory.mint()?;
            let (second_login, second_token) = factory.mint()?;
            let s1 = encrypt_fixture(&first_login, &[31; 16])?;
            let t1 = encrypt_fixture(&first_login, &first_token)?;
            let s2 = encrypt_fixture(&second_login, &[47; 16])?;
            let t2 = encrypt_fixture(&second_login, &second_token)?;
            crate::custody::native_roundtrip_fixture(
                first_login,
                mode,
                first_token,
                &s1[..n],
                &t1[..n],
            )?;
            crate::custody::native_roundtrip_fixture(
                second_login,
                mode,
                second_token,
                &s2[..n],
                &t2[..n],
            )?;
        }
        Ok(())
    }
}
