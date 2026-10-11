//! Sole approved unsafe boundary. ABI declarations are scoped to OpenSSL3.5.9
//! C headers on qualified Linux targets. No default-context handle is exposed.
#![allow(unsafe_code)]
use crate::custody::{Backend, Cipher, Error, KeyMode, implicit_valid};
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
    key: Key,
    next_secret: bool,
    modulus: usize,
}
impl Native {
    pub(crate) fn new(mode: KeyMode) -> Result<(Self, [u8; 4]), Error> {
        let context = Context::new()?;
        Self::from_context(context, mode)
    }
    fn from_context(context: Rc<Context>, mode: KeyMode) -> Result<(Self, [u8; 4]), Error> {
        let key = Key::new(context.clone(), mode)?;
        let secret_op = key.decryptor()?;
        let token_op = key.decryptor()?;
        let mut token = [0; 4];
        // SAFETY: exact owned public child generates fixed4-byte challenge; no
        // RAND_bytes_ex/default-context/provider-random dispatch is used here.
        if unsafe {
            EVP_RAND_generate(
                context.public,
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
        let modulus = match mode {
            KeyMode::LegacyLogin1024 => 128,
            KeyMode::OfflineFixture2048 => 256,
        };
        Ok((
            Self {
                secret_op,
                token_op,
                key,
                next_secret: true,
                modulus,
            },
            token,
        ))
    }
}
impl Backend for Native {
    type Cipher = NativeCipher;
    fn prepare_pair(&mut self) -> Result<(), Error> {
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
        // SAFETY: both initialized arrays readable for exactly4 bytes. Native
        // primitive content-independence is not a whole Rust/application proof.
        unsafe { CRYPTO_memcmp(a.as_ptr().cast(), b.as_ptr().cast(), 4) == 0 }
    }
    fn ciphers(&mut self, secret: &[u8; 16]) -> Result<(NativeCipher, NativeCipher), Error> {
        let incoming = NativeCipher::new(self.key.context.clone(), secret, 0)?;
        let outgoing = NativeCipher::new(self.key.context.clone(), secret, 1)?;
        Ok((incoming, outgoing))
    }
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
        }
        Ok(())
    }
}
