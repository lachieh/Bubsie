//! AuthenticationServices owns the passkey prompt. Retain its weak delegate
//! for the duration of the request, on the same main thread as Rune's view.
use super::CANCELLED;
use crate::engine::{Inbox, Notice};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_authentication_services::{
    ASAuthorization, ASAuthorizationController as Controller, ASAuthorizationControllerDelegate,
    ASAuthorizationControllerPresentationContextProviding,
    ASAuthorizationPlatformPublicKeyCredentialAssertion as Assertion,
    ASAuthorizationPlatformPublicKeyCredentialDescriptor as Descriptor,
    ASAuthorizationPlatformPublicKeyCredentialProvider as Provider,
    ASAuthorizationPlatformPublicKeyCredentialRegistration as Registration,
    ASAuthorizationPublicKeyCredentialAssertion, ASAuthorizationPublicKeyCredentialRegistration,
    ASAuthorizationRequest,
    ASAuthorizationWebBrowserPlatformPublicKeyCredentialRegistrationRequest, ASPublicKeyCredential,
};
use objc2_foundation::{
    NSArray, NSData, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL,
    NSURLIsExcludedFromBackupKey,
};
use objc2_ui_kit::{UIApplication, UIWindow, UIWindowScene};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};

#[unsafe(no_mangle)]
pub extern "C" fn bubsie_main() {
    crate::start();
}

pub fn exclude_journal_from_backup(directory: &std::path::Path) -> Option<()> {
    let path = NSString::from_str(directory.to_str()?);
    let url = NSURL::fileURLWithPath_isDirectory(&path, true);
    // Mark the directory so each atomic replacement of the journal is covered.
    // SAFETY: Apple defines this URL resource key as a Boolean NSNumber.
    unsafe {
        url.setResourceValue_forKey_error(
            Some(&NSNumber::new_bool(true)),
            NSURLIsExcludedFromBackupKey,
        )
    }
    .ok()
}

static SETTINGS: std::sync::OnceLock<extern "C" fn()> = std::sync::OnceLock::new();

#[unsafe(no_mangle)]
pub extern "C" fn bubsie_register_settings(open: extern "C" fn()) {
    let _ = SETTINGS.set(open);
}

pub fn open_settings() -> Option<()> {
    SETTINGS.get().map(|open| open())
}

type ShowPicker = extern "C" fn(i64, *const c_char, *const c_char, *const c_char);
static SHOW_PICKER: std::sync::OnceLock<ShowPicker> = std::sync::OnceLock::new();

#[unsafe(no_mangle)]
pub extern "C" fn bubsie_register_picker(show: ShowPicker) {
    let _ = SHOW_PICKER.set(show);
}

pub fn pick(id: i64, label: &str, value: &str, max: Option<&str>) -> Option<()> {
    let label = CString::new(label).ok()?;
    let value = CString::new(value).ok()?;
    let max = max.map(CString::new).transpose().ok()?;
    SHOW_PICKER.get()?(
        id,
        label.as_ptr(),
        value.as_ptr(),
        max.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
    );
    Some(())
}

#[unsafe(no_mangle)]
pub extern "C" fn bubsie_finish_picker(id: i64, value: *const c_char) {
    let value = (!value.is_null()).then(|| {
        // SAFETY: Swift supplies a nul-terminated string valid for this call.
        unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned()
    });
    super::picked(id, value);
}

struct Prompt {
    anchor: Retained<UIWindow>,
    inbox: Inbox,
    offer: Option<i64>,
}

type Active = (Retained<Controller>, Retained<Delegate>);
thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "BubsiePasskeyDelegate"]
    #[thread_kind = MainThreadOnly]
    #[ivars = Prompt]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl ASAuthorizationControllerDelegate for Delegate {
        #[unsafe(method(authorizationController:didCompleteWithAuthorization:))]
        fn received(&self, controller: &Controller, authorization: &ASAuthorization) {
            self.finish(controller, response(authorization));
        }

        #[unsafe(method(authorizationController:didCompleteWithError:))]
        fn cancelled(&self, controller: &Controller, _: &NSError) {
            self.finish(controller, None);
        }
    }

    // objc2's ASPresentationAnchor type alias is only available on macOS.
    // On iOS the protocol returns a UIWindow.
    unsafe impl ASAuthorizationControllerPresentationContextProviding for Delegate {
        #[unsafe(method_id(presentationAnchorForAuthorizationController:))]
        fn presentation_anchor(&self, _: &Controller) -> Retained<UIWindow> {
            self.ivars().anchor.clone()
        }
    }
);

impl Delegate {
    fn finish(&self, controller: &Controller, response: Option<String>) {
        let prompt =
            ACTIVE.with_borrow_mut(|slot| slot.take_if(|(c, _)| std::ptr::eq(&**c, controller)));
        if prompt.is_none() {
            return;
        }
        if let Some(id) = self.ivars().offer {
            if let Some(response) = response {
                self.ivars().inbox.deliver(Notice::Autofilled(id, response));
            }
        } else {
            self.ivars().inbox.deliver(Notice::Credential(
                response.ok_or_else(|| CANCELLED.to_owned()),
            ));
        }
    }
}

fn decode(value: &Value) -> Option<Retained<NSData>> {
    let bytes = URL_SAFE_NO_PAD.decode(value.as_str()?).ok()?;
    (!bytes.is_empty()).then(|| NSData::with_bytes(&bytes))
}

fn encode(value: Retained<NSData>) -> String {
    URL_SAFE_NO_PAD.encode(value.to_vec())
}

fn response(authorization: &ASAuthorization) -> Option<String> {
    // SAFETY: Read immutable, retained data on the authorization callback's
    // main thread. Check the credential's concrete class before each cast.
    let (id, response) = unsafe {
        let credential = authorization.credential();
        let object: &AnyObject = (*credential).as_ref();
        if let Some(key) = object.downcast_ref::<Registration>() {
            (
                encode(key.credentialID()),
                json!({
                    "attestationObject":encode(key.rawAttestationObject()?),
                    "clientDataJSON":encode(key.rawClientDataJSON()),
                    "transports":["internal","hybrid"],
                }),
            )
        } else {
            let key = object.downcast_ref::<Assertion>()?;
            (
                encode(key.credentialID()),
                json!({
                    "authenticatorData":encode(key.rawAuthenticatorData()),
                    "clientDataJSON":encode(key.rawClientDataJSON()),
                    "signature":encode(key.signature()),
                    "userHandle":encode(key.userID()),
                }),
            )
        }
    };
    Some(
        json!({"id":id,"rawId":id,"response":response,"type":"public-key",
        "authenticatorAttachment":"platform","clientExtensionResults":{}})
        .to_string(),
    )
}

fn descriptors(items: &[Value]) -> Option<Retained<NSArray<Descriptor>>> {
    let mut descriptors = Vec::with_capacity(items.len());
    for item in items {
        let id = decode(&item["id"])?;
        // SAFETY: AuthenticationServices copies the non-empty credential identifier.
        descriptors.push(unsafe { Descriptor::initWithCredentialID(Descriptor::alloc(), &id) });
    }
    Some(NSArray::from_retained_slice(&descriptors))
}

fn request(register: bool, options: &Value) -> Option<Retained<ASAuthorizationRequest>> {
    let rp = if register {
        &options["rp"]["id"]
    } else {
        &options["rpId"]
    };
    let relying_party = NSString::from_str(rp.as_str()?);
    let challenge = decode(&options["challenge"])?;
    // SAFETY: These iOS 16+ methods take borrowed Foundation objects and
    // return owned requests. No underlying byte buffers escape this call.
    unsafe {
        let provider = Provider::initWithRelyingPartyIdentifier(Provider::alloc(), &relying_party);
        if register {
            let user = &options["user"];
            let name = NSString::from_str(user["name"].as_str()?);
            let id = decode(&user["id"])?;
            let request = provider.createCredentialRegistrationRequestWithChallenge_name_userID(
                &challenge, &name, &id,
            );
            // iOS 17.4 added the exclusion list to the platform request.
            if request.respondsToSelector(sel!(setExcludedCredentials:))
                && let Some(existing) = options["excludeCredentials"].as_array()
                && !existing.is_empty()
            {
                let excluded = descriptors(existing)?;
                request.setExcludedCredentials(Some(&excluded));
            }
            return Some(request.into_super());
        }
        let request = provider.createCredentialAssertionRequestWithChallenge(&challenge);
        if let Some(allowed) = options["allowCredentials"]
            .as_array()
            .filter(|list| !list.is_empty())
        {
            let allowed = descriptors(allowed)?;
            request.setAllowedCredentials(&allowed);
        }
        Some(request.into_super())
    }
}

fn present(register: bool, options: &str, inbox: Inbox, offer: Option<i64>) -> Option<()> {
    let mtm = MainThreadMarker::new()?;
    let anchor = UIApplication::sharedApplication(mtm)
        .connectedScenes()
        .iter()
        .find_map(|scene| scene.downcast_ref::<UIWindowScene>()?.keyWindow())?;
    let request = request(register, &serde_json::from_str(options).ok()?)?;
    let delegate = Delegate::alloc(mtm).set_ivars(Prompt {
        anchor,
        inbox,
        offer,
    });
    // SAFETY: The main-thread check above is required by UIKit. ACTIVE keeps
    // the controller and both weak delegate properties alive until completion.
    unsafe {
        let delegate: Retained<Delegate> = msg_send![super(delegate), init];
        let controller = Controller::initWithAuthorizationRequests(
            Controller::alloc(),
            &NSArray::from_retained_slice(&[request]),
        );
        controller.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        controller.setPresentationContextProvider(Some(ProtocolObject::from_ref(&*delegate)));
        ACTIVE.set(Some((controller.clone(), delegate)));
        if offer.is_some() {
            controller.performAutoFillAssistedRequests();
        } else {
            controller.performRequests();
        }
    }
    Some(())
}

pub fn passkey(register: bool, options: String, inbox: Inbox) {
    if present(register, &options, inbox.clone(), None).is_none() {
        inbox.deliver(Notice::Credential(Err(CANCELLED.to_owned())));
    }
}

pub fn suggest(id: i64, options: String, inbox: Inbox) {
    let _ = present(false, &options, inbox, Some(id));
}

pub fn dismiss(id: i64) {
    let active = ACTIVE
        .with_borrow_mut(|slot| slot.take_if(|(_, delegate)| delegate.ivars().offer == Some(id)));
    if let Some((controller, _delegate)) = active {
        // SAFETY: ACTIVE is thread-local to the UIKit thread. Remove the
        // request before cancellation can call the delegate again.
        unsafe { controller.cancel() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::ClassType;
    use objc2_authentication_services::{
        ASAuthorizationPlatformPublicKeyCredentialAssertionRequest as SignIn,
        ASAuthorizationPlatformPublicKeyCredentialRegistrationRequest as Enroll,
        ASAuthorizationPublicKeyCredentialAssertionRequest,
        ASAuthorizationPublicKeyCredentialDescriptor,
        ASAuthorizationPublicKeyCredentialRegistrationRequest,
    };

    #[test]
    fn journal_directory_is_excluded_from_device_backups() {
        let directory = tempfile::tempdir().unwrap();
        exclude_journal_from_backup(directory.path()).unwrap();
        let path = NSString::from_str(directory.path().to_str().unwrap());
        let url = NSURL::fileURLWithPath_isDirectory(&path, true);
        let mut value = None;
        // SAFETY: Foundation returns an object for this key, checked below.
        unsafe { url.getResourceValue_forKey_error(&mut value, NSURLIsExcludedFromBackupKey) }
            .unwrap();
        assert!(value.unwrap().downcast_ref::<NSNumber>().unwrap().as_bool());
    }

    #[test]
    fn passkey_delegate_registers_the_anchor_and_completion_callbacks() {
        let delegate = Delegate::class();
        for callback in [
            sel!(presentationAnchorForAuthorizationController:),
            sel!(authorizationController:didCompleteWithAuthorization:),
            sel!(authorizationController:didCompleteWithError:),
        ] {
            assert!(delegate.instance_method(callback).is_some(), "{callback}");
        }
    }

    #[test]
    fn enrollment_passes_the_account_and_existing_credentials_to_apple() {
        let options = json!({
            "rp": {"id":"family.example.test"},
            "user": {"id":"YWxpY2U", "name":"alice@example.test"},
            "challenge": URL_SAFE_NO_PAD.encode([37;32]),
            "excludeCredentials": [{"id":"_-4"}],
        });
        let native = request(true, &options).unwrap();
        let enroll = native.downcast_ref::<Enroll>().unwrap();
        // SAFETY: Inspect the immutable properties of the typed request just created.
        unsafe {
            assert_eq!(
                enroll.relyingPartyIdentifier().to_string(),
                "family.example.test"
            );
            assert_eq!(enroll.name().to_string(), "alice@example.test");
            assert_eq!(enroll.userID().to_vec(), b"alice");
            assert_eq!(enroll.challenge().to_vec(), [37; 32]);
            if enroll.respondsToSelector(sel!(excludedCredentials)) {
                let excluded = enroll.excludedCredentials().unwrap();
                assert_eq!(excluded.len(), 1);
                assert_eq!(
                    excluded.objectAtIndex(0).credentialID().to_vec(),
                    [255, 238]
                );
            }
        }
    }

    #[test]
    fn sign_in_preserves_the_server_credential_list_and_rejects_invalid_ids() {
        let mut options = json!({
            "rpId":"family.example.test",
            "challenge":URL_SAFE_NO_PAD.encode([14;32]),
            "allowCredentials":[{"id":"AAE"},{"id":"_w"}],
        });
        let native = request(false, &options).unwrap();
        let login = native.downcast_ref::<SignIn>().unwrap();
        // SAFETY: The downcast above establishes the assertion request type.
        unsafe {
            assert_eq!(
                login.relyingPartyIdentifier().to_string(),
                "family.example.test"
            );
            assert_eq!(login.challenge().to_vec(), [14; 32]);
            let allowed = login.allowedCredentials();
            assert_eq!(allowed.len(), 2);
            assert_eq!(allowed.objectAtIndex(0).credentialID().to_vec(), [0, 1]);
            assert_eq!(allowed.objectAtIndex(1).credentialID().to_vec(), [255]);
        }
        options["allowCredentials"][0]["id"] = json!("!");
        assert!(request(false, &options).is_none());
        options["allowCredentials"] = json!([]);
        assert!(request(false, &options).is_some());
    }
}
