//! Pure provider planning/correlation contract. No authentication implementation.
use crate::login_gate::LoginHello;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EvidenceStatus {
    /// No verified evidence has been asserted by the caller.
    #[default]
    Unverified,
    /// Caller-asserted evidence custody only, never cryptographic or release proof.
    Verified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthRequirement {
    RsaKeyEncodingAndPadding,
    ChallengeFreshnessAndBinding,
    DigestInputsAndFormatting,
    ServiceRequestSchema,
    ServiceResponseAndErrors,
    IdentityBinding,
    TransferAndUnauthenticatedPolicy,
    CipherActivationBoundary,
    CompressionActivationBoundary,
    ReviewedDependencies,
}

/// Independent caller planning assertions. Default asserts nothing verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AuthEvidence {
    pub rsa_key_encoding_and_padding: EvidenceStatus,
    pub challenge_freshness_and_binding: EvidenceStatus,
    pub digest_inputs_and_formatting: EvidenceStatus,
    pub service_request_schema: EvidenceStatus,
    pub service_response_and_errors: EvidenceStatus,
    pub identity_binding: EvidenceStatus,
    pub transfer_and_unauthenticated_policy: EvidenceStatus,
    pub cipher_activation_boundary: EvidenceStatus,
    pub compression_activation_boundary: EvidenceStatus,
    pub reviewed_dependencies: EvidenceStatus,
}

impl AuthEvidence {
    pub fn status(&self, requirement: AuthRequirement) -> EvidenceStatus {
        match requirement {
            AuthRequirement::RsaKeyEncodingAndPadding => self.rsa_key_encoding_and_padding,
            AuthRequirement::ChallengeFreshnessAndBinding => self.challenge_freshness_and_binding,
            AuthRequirement::DigestInputsAndFormatting => self.digest_inputs_and_formatting,
            AuthRequirement::ServiceRequestSchema => self.service_request_schema,
            AuthRequirement::ServiceResponseAndErrors => self.service_response_and_errors,
            AuthRequirement::IdentityBinding => self.identity_binding,
            AuthRequirement::TransferAndUnauthenticatedPolicy => {
                self.transfer_and_unauthenticated_policy
            }
            AuthRequirement::CipherActivationBoundary => self.cipher_activation_boundary,
            AuthRequirement::CompressionActivationBoundary => self.compression_activation_boundary,
            AuthRequirement::ReviewedDependencies => self.reviewed_dependencies,
        }
    }

    /// Fixed reporting order, not a protocol/security execution order.
    pub fn first_unverified(&self) -> Option<AuthRequirement> {
        [
            AuthRequirement::RsaKeyEncodingAndPadding,
            AuthRequirement::ChallengeFreshnessAndBinding,
            AuthRequirement::DigestInputsAndFormatting,
            AuthRequirement::ServiceRequestSchema,
            AuthRequirement::ServiceResponseAndErrors,
            AuthRequirement::IdentityBinding,
            AuthRequirement::TransferAndUnauthenticatedPolicy,
            AuthRequirement::CipherActivationBoundary,
            AuthRequirement::CompressionActivationBoundary,
            AuthRequirement::ReviewedDependencies,
        ]
        .into_iter()
        .find(|requirement| self.status(*requirement) == EvidenceStatus::Unverified)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAvailability {
    Unavailable,
    Available,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractReadiness {
    Unavailable,
    MissingEvidence(AuthRequirement),
    /// Planning flags only; does not permit authentication or gate advancement.
    CallerAssertedContractComplete,
}

pub fn contract_readiness(
    availability: ProviderAvailability,
    evidence: AuthEvidence,
) -> ContractReadiness {
    if availability == ProviderAvailability::Unavailable {
        ContractReadiness::Unavailable
    } else if let Some(requirement) = evidence.first_unverified() {
        ContractReadiness::MissingEvidence(requirement)
    } else {
        ContractReadiness::CallerAssertedContractComplete
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthLimits {
    pub maximum_name_bytes: usize,
    pub maximum_name_utf16_units: usize,
    pub maximum_context_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthContractError {
    InvalidLimits,
    InvalidBinding,
    EmptyName,
    NameLimit,
    EmptyContext,
    ContextLimit,
    ResponseShape,
    BindingMismatch,
    NotProviderVerified,
    IdentityMismatch,
}

impl AuthLimits {
    pub fn validate(&self) -> Result<(), AuthContractError> {
        if !(1..=48).contains(&self.maximum_name_bytes)
            || !(1..=16).contains(&self.maximum_name_utf16_units)
            || self.maximum_context_bytes == 0
            || self.maximum_context_bytes > i32::MAX as usize
        {
            return Err(AuthContractError::InvalidLimits);
        }
        Ok(())
    }
}

/// Manager-local correlation only. Caller must preserve its manager association.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestBinding {
    pub connection_slot: usize,
    pub connection_generation: u64,
    pub attempt: u64,
}

impl RequestBinding {
    pub fn validate(&self) -> Result<(), AuthContractError> {
        if self.connection_generation == 0 || self.attempt == 0 {
            return Err(AuthContractError::InvalidBinding);
        }
        Ok(())
    }
}

fn validate_identity(
    identity: LoginHello<'_>,
    limits: AuthLimits,
) -> Result<(), AuthContractError> {
    if identity.name.is_empty() {
        return Err(AuthContractError::EmptyName);
    }
    if identity.name.len() > limits.maximum_name_bytes {
        return Err(AuthContractError::NameLimit);
    }
    let mut available = limits.maximum_name_utf16_units;
    for character in identity.name.chars() {
        available = available
            .checked_sub(character.len_utf16())
            .ok_or(AuthContractError::NameLimit)?;
    }
    Ok(())
}

/// Opaque context has no assigned digest, secret, credential or service format.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AuthRequest<'a> {
    binding: RequestBinding,
    identity: LoginHello<'a>,
    context: &'a [u8],
    limits: AuthLimits,
}

impl core::fmt::Debug for AuthRequest<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AuthRequest { content: [redacted] }")
    }
}

impl<'a> AuthRequest<'a> {
    pub fn new(
        identity: LoginHello<'a>,
        binding: RequestBinding,
        context: &'a [u8],
        limits: AuthLimits,
    ) -> Result<Self, AuthContractError> {
        limits.validate()?;
        binding.validate()?;
        validate_identity(identity, limits)?;
        if context.is_empty() {
            return Err(AuthContractError::EmptyContext);
        }
        if context.len() > limits.maximum_context_bytes {
            return Err(AuthContractError::ContextLimit);
        }
        Ok(Self {
            binding,
            identity,
            context,
            limits,
        })
    }
    pub fn binding(&self) -> RequestBinding {
        self.binding
    }
    pub fn claimed_identity(&self) -> LoginHello<'a> {
        self.identity
    }
    pub fn context(&self) -> &'a [u8] {
        self.context
    }
    pub fn limits(&self) -> AuthLimits {
        self.limits
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderVerdict {
    /// Provider assertion only, not cryptographic proof or login permission.
    Verified,
    Unverified,
    Rejected,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AuthResponse<'a> {
    binding: RequestBinding,
    verdict: ProviderVerdict,
    identity: Option<LoginHello<'a>>,
}

impl core::fmt::Debug for AuthResponse<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AuthResponse")
            .field("verdict", &self.verdict)
            .finish_non_exhaustive()
    }
}

impl<'a> AuthResponse<'a> {
    pub fn new(
        binding: RequestBinding,
        verdict: ProviderVerdict,
        identity: Option<LoginHello<'a>>,
        limits: AuthLimits,
    ) -> Result<Self, AuthContractError> {
        limits.validate()?;
        binding.validate()?;
        if (verdict == ProviderVerdict::Verified) != identity.is_some() {
            return Err(AuthContractError::ResponseShape);
        }
        if let Some(identity) = identity {
            validate_identity(identity, limits)?;
        }
        Ok(Self {
            binding,
            verdict,
            identity,
        })
    }
    pub fn binding(&self) -> RequestBinding {
        self.binding
    }
    pub fn verdict(&self) -> ProviderVerdict {
        self.verdict
    }
    pub fn claimed_identity(&self) -> Option<LoginHello<'a>> {
        self.identity
    }
}

/// Private provider assertion with checked shape, request binding and requested
/// username. The provider-returned UUID is retained independently of LoginStart
/// claims; no service/cryptographic proof or LoginGate consumer exists.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CheckedProviderClaim<'a> {
    binding: RequestBinding,
    identity: LoginHello<'a>,
}
impl core::fmt::Debug for CheckedProviderClaim<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CheckedProviderClaim { content: [redacted] }")
    }
}
impl<'a> CheckedProviderClaim<'a> {
    pub fn binding(&self) -> RequestBinding {
        self.binding
    }
    pub fn claimed_identity(&self) -> LoginHello<'a> {
        self.identity
    }
}

/// Require exact request binding and requested username bytes. Retain the
/// provider-returned profile UUID independently of the caller-claimed UUID.
/// The provider composes that UUID with the requested username: the relayed
/// Authlib response has no name field. This checks a provider assertion only,
/// never session-service proof, identity authentication or login permission.
pub fn validate_response<'a>(
    request: &AuthRequest<'_>,
    response: &AuthResponse<'a>,
) -> Result<CheckedProviderClaim<'a>, AuthContractError> {
    if response.binding != request.binding {
        return Err(AuthContractError::BindingMismatch);
    }
    if response.verdict != ProviderVerdict::Verified {
        return Err(AuthContractError::NotProviderVerified);
    }
    let identity = response.identity.ok_or(AuthContractError::ResponseShape)?;
    validate_identity(identity, request.limits)?;
    if identity.name != request.identity.name {
        return Err(AuthContractError::IdentityMismatch);
    }
    Ok(CheckedProviderClaim {
        binding: request.binding,
        identity,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderFailure {
    Unavailable,
    Rejected,
    Fault,
}

/// Future host interface only: no implementation and no invocation in production.
/// Availability/evidence and Verified results remain untrusted provider assertions.
pub trait AuthenticationProvider {
    fn availability(&self) -> ProviderAvailability;
    fn evidence(&self) -> AuthEvidence;
    fn verify<'a>(
        &'a mut self,
        request: &'a AuthRequest<'_>,
    ) -> Result<AuthResponse<'a>, ProviderFailure>;
}
