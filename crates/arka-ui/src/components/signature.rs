//! F-31: badges y detalle de la firma (GPG/SSH) de commits y tags.

use arka_contract::{
    SignatureDto, SignatureKindDto, SignatureLevelDto, SignatureStatusDto, VcCommitSignature,
};
use leptos::prelude::*;

use crate::format::{group_fingerprint, signature_class, signature_icon, signature_trust_label};
use crate::i18n::t;
use crate::icons::Icon;
use crate::ipc::call;
use crate::util::{format_date, spawn};

/// Nombre corto del estado.
pub fn status_label(status: SignatureStatusDto) -> String {
    match status {
        SignatureStatusDto::Good => t("signature.good"),
        SignatureStatusDto::Bad => t("signature.bad"),
        SignatureStatusDto::Untrusted => t("signature.untrusted"),
        SignatureStatusDto::ExpiredSignature => t("signature.expired_signature"),
        SignatureStatusDto::ExpiredKey => t("signature.expired_key"),
        SignatureStatusDto::RevokedKey => t("signature.revoked_key"),
        SignatureStatusDto::CannotCheck => t("signature.cannot_check"),
        SignatureStatusDto::Unsigned => t("signature.unsigned"),
    }
}

/// Explicación del resultado en el idioma de la interfaz.
pub fn status_explanation(sig: &SignatureDto) -> String {
    let ssh = sig.kind == Some(SignatureKindDto::Ssh);
    match sig.status {
        SignatureStatusDto::Good if ssh => t("signature.explain_good_ssh"),
        SignatureStatusDto::Good => t("signature.explain_good"),
        SignatureStatusDto::Bad => t("signature.explain_bad"),
        SignatureStatusDto::Untrusted if ssh => t("signature.explain_untrusted_ssh"),
        SignatureStatusDto::Untrusted => t("signature.explain_untrusted"),
        SignatureStatusDto::ExpiredSignature => t("signature.explain_expired_signature"),
        SignatureStatusDto::ExpiredKey => t("signature.explain_expired_key"),
        SignatureStatusDto::RevokedKey => t("signature.explain_revoked_key"),
        SignatureStatusDto::CannotCheck if ssh => t("signature.explain_cannot_check_ssh"),
        SignatureStatusDto::CannotCheck => t("signature.explain_cannot_check"),
        SignatureStatusDto::Unsigned => t("signature.unsigned"),
    }
}

fn kind_label(kind: Option<SignatureKindDto>) -> &'static str {
    match kind {
        Some(SignatureKindDto::Gpg) => "GPG",
        Some(SignatureKindDto::Ssh) => "SSH",
        Some(SignatureKindDto::X509) => "X.509",
        None => "",
    }
}

/// Texto del tooltip del badge: estado, firmante y explicación.
fn badge_title(sig: &SignatureDto) -> String {
    let mut lines = vec![format!(
        "{} {}",
        status_label(sig.status),
        kind_label(sig.kind)
    )];
    if let Some(signer) = &sig.signer {
        lines.push(signer.clone());
    }
    lines.push(status_explanation(sig));
    lines.join("\n")
}

/// Badge discreto (solo icono) o con etiqueta. Sin firma no se pinta nada.
#[component]
pub fn SignatureBadge(
    signature: SignatureDto,
    #[prop(optional)] label: bool,
    #[prop(optional, into)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    if signature.level == SignatureLevelDto::Unsigned {
        return ().into_any();
    }
    let class = signature_class(signature.level);
    let icon = signature_icon(signature.level);
    let title = badge_title(&signature);
    let aria = format!(
        "{}: {}",
        t("signature.aria"),
        status_label(signature.status)
    );
    let text = label.then(|| status_label(signature.status));
    match on_click {
        Some(cb) => view! {
            <button
                type="button"
                class=class
                title=title
                aria-label=aria
                on:click=move |e| {
                    e.stop_propagation();
                    cb.run(());
                }
            >
                <Icon name=icon />
                {text}
            </button>
        }
        .into_any(),
        None => view! {
            <span class=class title=title role="img" aria-label=aria>
                <Icon name=icon />
                {text}
            </span>
        }
        .into_any(),
    }
}

/// Firmante, clave o huella, estado, fecha y explicación.
#[component]
pub fn SignatureDetails(signature: SignatureDto) -> impl IntoView {
    let sig = signature;
    let row = |label: String, value: String, mono: bool| {
        view! {
            <div class="sig-row">
                <dt>{label}</dt>
                <dd class:mono=mono>{value}</dd>
            </div>
        }
    };
    let fingerprint = sig
        .primary_fingerprint
        .clone()
        .or_else(|| sig.fingerprint.clone());
    view! {
        <div class="sig-details">
            <div class="sig-head">
                <SignatureBadge signature=sig.clone() label=true />
                <span class="muted">{kind_label(sig.kind)}</span>
            </div>
            <p class="sig-explanation">{status_explanation(&sig)}</p>
            <dl class="sig-fields">
                {sig.signer.clone().map(|v| row(t("signature.signer"), v, false))}
                {sig.key.clone().map(|v| row(t("signature.key"), v, true))}
                {fingerprint.map(|v| row(t("signature.fingerprint"), group_fingerprint(&v), true))}
                {sig.trust.as_deref().map(|v| row(t("signature.trust"), signature_trust_label(v), false))}
                {sig.date.clone().map(|v| row(t("signature.date"), format_date(&v), false))}
            </dl>
        </div>
    }
}

/// Sección «Firma» del detalle de un commit: verificación completa bajo demanda.
#[component]
pub fn CommitSignature(repo: String, #[prop(into)] hash: Signal<String>) -> impl IntoView {
    let repo = StoredValue::new(repo);
    let signature = RwSignal::new(None::<SignatureDto>);
    let seq = StoredValue::new(0u64);
    Effect::new(move |_| {
        let hash = hash.get();
        signature.set(None);
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        let repo = repo.get_value();
        spawn(async move {
            // Un fallo aquí no debe molestar: el detalle del commit sigue siendo útil sin firma.
            let result = call(VcCommitSignature { repo, hash }).await;
            if seq.try_with_value(|n| *n) == Some(id)
                && let Ok(sig) = result
            {
                signature.try_set(Some(sig));
            }
        });
    });
    move || {
        signature
            .get()
            .filter(|s| s.level != SignatureLevelDto::Unsigned)
            .map(|sig| {
                view! {
                    <section class="commit-signature" aria-label=move || t("signature.section")>
                        <strong class="sig-title">{move || t("signature.section")}</strong>
                        <SignatureDetails signature=sig />
                    </section>
                }
            })
    }
}
