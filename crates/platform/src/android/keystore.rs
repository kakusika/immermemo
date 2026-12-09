//! Encrypts the access token with a key that never leaves the Android
//! Keystore, reached over JNI: `java.security.KeyStore` (the
//! `"AndroidKeyStore"` provider) and `javax.crypto.Cipher`, both plain
//! platform APIs, so nothing here needs a Gradle-managed dependency.
//!
//! This module can only be exercised by running the app on a device -- there
//! is no way to run real JNI calls in this workspace's own tests, and a
//! typo in a JNI method signature fails at runtime, not at compile time.
//! What *is* tested on desktop is the blob format around the ciphertext
//! ([`crate::token_blob`]).

use std::path::PathBuf;

use anyhow::{Context, Result};
use jni::objects::{JByteArray, JObject, JObjectArray, JString, JValue};
use jni::sys::jint;
use jni::{Env, JavaVM, jni_sig, jni_str};

use immermemo_core::{TokenStore, token_blob};

/// The alias the key is filed under in the Keystore. Fixed: this app has
/// exactly one token to protect.
const KEY_ALIAS: &str = "immermemo-remote-token";

/// `android.security.keystore.KeyProperties.PURPOSE_ENCRYPT | PURPOSE_DECRYPT`.
/// Hardcoded rather than read over JNI: these are long-stable public API
/// constants (1 and 2), and skipping the lookup is one less signature that
/// can be gotten wrong.
const PURPOSE_ENCRYPT_AND_DECRYPT: jint = 1 | 2;
/// `javax.crypto.Cipher.ENCRYPT_MODE` / `DECRYPT_MODE`, same reasoning.
const CIPHER_ENCRYPT_MODE: jint = 1;
const CIPHER_DECRYPT_MODE: jint = 2;

const TRANSFORMATION: &str = "AES/GCM/NoPadding";
const GCM_TAG_BITS: jint = 128;

pub struct AndroidKeystoreTokenStore {
    path: PathBuf,
}

impl AndroidKeystoreTokenStore {
    /// Reaches the Keystore through the process's JVM, which
    /// [`super::activity::init`] registers; until then, loading and saving fail.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Loads the AES key from the Keystore, generating it on first use.
    fn secret_key<'a>(&self, env: &mut Env<'a>) -> Result<JObject<'a>> {
        let ks_class = env.find_class(jni_str!("java/security/KeyStore"))?;
        let provider = env.new_string("AndroidKeyStore")?;
        let ks = env
            .call_static_method(
                ks_class,
                jni_str!("getInstance"),
                jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
                &[JValue::Object(&provider)],
            )?
            .l()?;
        env.call_method(
            &ks,
            jni_str!("load"),
            jni_sig!("(Ljava/security/KeyStore$LoadStoreParameter;)V"),
            &[JValue::Object(&JObject::null())],
        )?;
        check_exception(env, "KeyStore.load")?;

        let alias = env.new_string(KEY_ALIAS)?;
        let has_key = env
            .call_method(
                &ks,
                jni_str!("containsAlias"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&alias)],
            )?
            .z()?;
        if !has_key {
            self.generate_key(env, &alias)?;
        }

        let key = env
            .call_method(
                &ks,
                jni_str!("getKey"),
                jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
                &[JValue::Object(&alias), JValue::Object(&JObject::null())],
            )?
            .l()?;
        check_exception(env, "KeyStore.getKey")?;
        Ok(key)
    }

    fn generate_key(&self, env: &mut Env, alias: &JString) -> Result<()> {
        let kg_class = env.find_class(jni_str!("javax/crypto/KeyGenerator"))?;
        let algo = env.new_string("AES")?;
        let provider = env.new_string("AndroidKeyStore")?;
        let kg = env
            .call_static_method(
                kg_class,
                jni_str!("getInstance"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"),
                &[JValue::Object(&algo), JValue::Object(&provider)],
            )?
            .l()?;
        check_exception(env, "KeyGenerator.getInstance")?;

        let builder_class = env.find_class(jni_str!(
            "android/security/keystore/KeyGenParameterSpec$Builder"
        ))?;
        let builder = env.new_object(
            builder_class,
            jni_sig!("(Ljava/lang/String;I)V"),
            &[
                JValue::Object(alias),
                JValue::Int(PURPOSE_ENCRYPT_AND_DECRYPT),
            ],
        )?;
        check_exception(env, "KeyGenParameterSpec.Builder")?;

        let gcm = env.new_string("GCM")?;
        let block_modes = JObjectArray::<JString>::new(env, 1, &gcm)?;
        env.call_method(
            &builder,
            jni_str!("setBlockModes"),
            jni_sig!(
                "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"
            ),
            &[JValue::Object(&block_modes)],
        )?;
        check_exception(env, "KeyGenParameterSpec.Builder.setBlockModes")?;

        let no_padding = env.new_string("NoPadding")?;
        let paddings = JObjectArray::<JString>::new(env, 1, &no_padding)?;
        env.call_method(
            &builder,
            jni_str!("setEncryptionPaddings"),
            jni_sig!(
                "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"
            ),
            &[JValue::Object(&paddings)],
        )?;
        check_exception(env, "KeyGenParameterSpec.Builder.setEncryptionPaddings")?;

        let spec = env
            .call_method(
                &builder,
                jni_str!("build"),
                jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
                &[],
            )?
            .l()?;
        check_exception(env, "KeyGenParameterSpec.Builder.build")?;

        env.call_method(
            &kg,
            jni_str!("init"),
            jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
            &[JValue::Object(&spec)],
        )?;
        check_exception(env, "KeyGenerator.init")?;

        env.call_method(
            &kg,
            jni_str!("generateKey"),
            jni_sig!("()Ljavax/crypto/SecretKey;"),
            &[],
        )?;
        check_exception(env, "KeyGenerator.generateKey")
    }

    fn cipher<'a>(&self, env: &mut Env<'a>) -> Result<JObject<'a>> {
        let cipher_class = env.find_class(jni_str!("javax/crypto/Cipher"))?;
        let transformation = env.new_string(TRANSFORMATION)?;
        let cipher = env
            .call_static_method(
                cipher_class,
                jni_str!("getInstance"),
                jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
                &[JValue::Object(&transformation)],
            )?
            .l()?;
        check_exception(env, "Cipher.getInstance")?;
        Ok(cipher)
    }

    fn encrypt(&self, env: &mut Env, plaintext: &[u8]) -> Result<Vec<u8>> {
        let key = self.secret_key(env)?;
        let cipher = self.cipher(env)?;
        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;)V"),
            &[JValue::Int(CIPHER_ENCRYPT_MODE), JValue::Object(&key)],
        )?;
        check_exception(env, "Cipher.init(ENCRYPT_MODE)")?;

        let iv_obj = env
            .call_method(&cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])?
            .l()?;
        let iv = env.convert_byte_array(env.cast_local::<JByteArray>(iv_obj)?)?;

        let input = env.byte_array_from_slice(plaintext)?;
        let output = env
            .call_method(
                &cipher,
                jni_str!("doFinal"),
                jni_sig!("([B)[B"),
                &[JValue::Object(&input)],
            )?
            .l()?;
        check_exception(env, "Cipher.doFinal(encrypt)")?;
        let ciphertext = env.convert_byte_array(env.cast_local::<JByteArray>(output)?)?;

        Ok(token_blob::encode(&iv, &ciphertext))
    }

    fn decrypt(&self, env: &mut Env, blob: &[u8]) -> Result<Vec<u8>> {
        let (iv, ciphertext) = token_blob::decode(blob)?;

        let key = self.secret_key(env)?;
        let cipher = self.cipher(env)?;

        let spec_class = env.find_class(jni_str!("javax/crypto/spec/GCMParameterSpec"))?;
        let iv_array = env.byte_array_from_slice(iv)?;
        let spec = env.new_object(
            spec_class,
            jni_sig!("(I[B)V"),
            &[JValue::Int(GCM_TAG_BITS), JValue::Object(&iv_array)],
        )?;
        check_exception(env, "GCMParameterSpec")?;

        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"),
            &[
                JValue::Int(CIPHER_DECRYPT_MODE),
                JValue::Object(&key),
                JValue::Object(&spec),
            ],
        )?;
        check_exception(env, "Cipher.init(DECRYPT_MODE)")?;

        let input = env.byte_array_from_slice(ciphertext)?;
        let output = env
            .call_method(
                &cipher,
                jni_str!("doFinal"),
                jni_sig!("([B)[B"),
                &[JValue::Object(&input)],
            )?
            .l()?;
        check_exception(env, "Cipher.doFinal(decrypt)")?;
        Ok(env.convert_byte_array(env.cast_local::<JByteArray>(output)?)?)
    }
}

impl TokenStore for AndroidKeystoreTokenStore {
    fn load(&self) -> Result<Option<String>> {
        let blob = match std::fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let plaintext = JavaVM::singleton()?.attach_current_thread(|env| {
            self.decrypt(env, &blob)
                .context("decrypting the saved token")
        })?;
        Ok(Some(String::from_utf8(plaintext)?))
    }

    fn save(&self, token: &str) -> Result<()> {
        let blob = JavaVM::singleton()?.attach_current_thread(|env| {
            self.encrypt(env, token.as_bytes())
                .context("encrypting the token")
        })?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.path, blob)?;
        Ok(())
    }
}

/// If a Java exception is pending, turns it into an `anyhow::Error` carrying
/// its message (also left on logcat via `exception_describe`) instead of
/// letting it cross back into Rust, where the `jni` crate would otherwise
/// abort the process.
fn check_exception(env: &mut Env, what: &str) -> Result<()> {
    let Some(thrown) = env.exception_occurred() else {
        return Ok(());
    };
    env.exception_describe();
    env.exception_clear();
    let message = env
        .call_method(
            &thrown,
            jni_str!("toString"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )
        .ok()
        .and_then(|v| v.l().ok())
        .and_then(|v| env.cast_local::<JString>(v).ok())
        .and_then(|s| s.try_to_string(env).ok())
        .unwrap_or_else(|| "<no message>".to_owned());
    anyhow::bail!("{what}: {message}")
}
