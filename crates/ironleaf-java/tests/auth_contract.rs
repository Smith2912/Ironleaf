//! Original provider assertion/correlation fixtures; no live authentication.
use ironleaf_java::{
    auth_contract::{
        AuthContractError, AuthEvidence, AuthLimits, AuthRequest, AuthRequirement, AuthResponse,
        ContractReadiness, EvidenceStatus, ProviderAvailability, ProviderVerdict, RequestBinding,
        contract_readiness, validate_response,
    },
    login::{LoginError, LoginLimits},
    login_gate::{LoginGate, LoginGateError, LoginHello, LoginPhase},
};

const LIMITS: AuthLimits = AuthLimits {
    maximum_name_bytes: 48,
    maximum_name_utf16_units: 16,
    maximum_context_bytes: 8,
};
const BINDING: RequestBinding = RequestBinding {
    connection_slot: 4,
    connection_generation: 2,
    attempt: 3,
};
const IDENTITY: LoginHello<'static> = LoginHello {
    name: "a",
    profile_id: [7; 16],
};

fn all_asserted() -> AuthEvidence {
    AuthEvidence {
        rsa_key_encoding_and_padding: EvidenceStatus::Verified,
        challenge_freshness_and_binding: EvidenceStatus::Verified,
        digest_inputs_and_formatting: EvidenceStatus::Verified,
        service_request_schema: EvidenceStatus::Verified,
        service_response_and_errors: EvidenceStatus::Verified,
        identity_binding: EvidenceStatus::Verified,
        transfer_and_unauthenticated_policy: EvidenceStatus::Verified,
        cipher_activation_boundary: EvidenceStatus::Verified,
        compression_activation_boundary: EvidenceStatus::Verified,
        reviewed_dependencies: EvidenceStatus::Verified,
    }
}

#[test]
fn default_evidence_blocks_planning_and_each_missing_flag_is_visible() {
    let empty = AuthEvidence::default();
    assert_eq!(
        contract_readiness(ProviderAvailability::Unavailable, all_asserted()),
        ContractReadiness::Unavailable
    );
    assert_eq!(
        contract_readiness(ProviderAvailability::Available, empty),
        ContractReadiness::MissingEvidence(AuthRequirement::RsaKeyEncodingAndPadding)
    );
    for (evidence, expected) in [
        (
            AuthEvidence {
                rsa_key_encoding_and_padding: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::RsaKeyEncodingAndPadding,
        ),
        (
            AuthEvidence {
                challenge_freshness_and_binding: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::ChallengeFreshnessAndBinding,
        ),
        (
            AuthEvidence {
                digest_inputs_and_formatting: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::DigestInputsAndFormatting,
        ),
        (
            AuthEvidence {
                service_request_schema: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::ServiceRequestSchema,
        ),
        (
            AuthEvidence {
                service_response_and_errors: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::ServiceResponseAndErrors,
        ),
        (
            AuthEvidence {
                identity_binding: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::IdentityBinding,
        ),
        (
            AuthEvidence {
                transfer_and_unauthenticated_policy: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::TransferAndUnauthenticatedPolicy,
        ),
        (
            AuthEvidence {
                cipher_activation_boundary: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::CipherActivationBoundary,
        ),
        (
            AuthEvidence {
                compression_activation_boundary: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::CompressionActivationBoundary,
        ),
        (
            AuthEvidence {
                reviewed_dependencies: EvidenceStatus::Unverified,
                ..all_asserted()
            },
            AuthRequirement::ReviewedDependencies,
        ),
    ] {
        assert_eq!(evidence.first_unverified(), Some(expected));
        assert_eq!(evidence.status(expected), EvidenceStatus::Unverified);
        assert_eq!(
            contract_readiness(ProviderAvailability::Available, evidence),
            ContractReadiness::MissingEvidence(expected)
        );
    }
    assert_eq!(
        contract_readiness(ProviderAvailability::Available, all_asserted()),
        ContractReadiness::CallerAssertedContractComplete
    );
}

#[test]
fn borrowed_request_admission_separates_units_bytes_context_and_binding()
-> Result<(), AuthContractError> {
    let name = "\u{1f600}".repeat(8);
    let identity = LoginHello {
        name: &name,
        ..IDENTITY
    };
    let request = AuthRequest::new(identity, BINDING, &[1; 8], LIMITS)?;
    assert_eq!(request.claimed_identity(), identity);
    assert_eq!(request.binding(), BINDING);
    assert_eq!(request.context(), &[1; 8]);
    assert_eq!(request.limits(), LIMITS);
    assert!(!format!("{request:?}").contains(&name));
    assert!(matches!(
        AuthRequest::new(IDENTITY, BINDING, &[], LIMITS),
        Err(AuthContractError::EmptyContext)
    ));
    assert!(matches!(
        AuthRequest::new(IDENTITY, BINDING, &[1; 9], LIMITS),
        Err(AuthContractError::ContextLimit)
    ));
    assert!(matches!(
        AuthRequest::new(
            LoginHello {
                name: "",
                ..IDENTITY
            },
            BINDING,
            &[1],
            LIMITS
        ),
        Err(AuthContractError::EmptyName)
    ));
    let too_many_units = "\u{1f600}".repeat(9);
    assert!(matches!(
        AuthRequest::new(
            LoginHello {
                name: &too_many_units,
                ..IDENTITY
            },
            BINDING,
            &[1],
            LIMITS
        ),
        Err(AuthContractError::NameLimit)
    ));
    assert!(matches!(
        AuthRequest::new(
            identity,
            BINDING,
            &[1],
            AuthLimits {
                maximum_name_bytes: 31,
                ..LIMITS
            }
        ),
        Err(AuthContractError::NameLimit)
    ));
    for binding in [
        RequestBinding {
            connection_generation: 0,
            ..BINDING
        },
        RequestBinding {
            attempt: 0,
            ..BINDING
        },
    ] {
        assert!(matches!(
            AuthRequest::new(IDENTITY, binding, &[1], LIMITS),
            Err(AuthContractError::InvalidBinding)
        ));
    }
    for limits in [
        AuthLimits {
            maximum_name_bytes: 0,
            ..LIMITS
        },
        AuthLimits {
            maximum_name_bytes: 49,
            ..LIMITS
        },
        AuthLimits {
            maximum_name_utf16_units: 0,
            ..LIMITS
        },
        AuthLimits {
            maximum_name_utf16_units: 17,
            ..LIMITS
        },
        AuthLimits {
            maximum_context_bytes: 0,
            ..LIMITS
        },
        AuthLimits {
            maximum_context_bytes: i32::MAX as usize + 1,
            ..LIMITS
        },
    ] {
        assert!(matches!(
            AuthRequest::new(IDENTITY, BINDING, &[1], limits),
            Err(AuthContractError::InvalidLimits)
        ));
    }
    Ok(())
}

#[test]
fn responses_require_shape_exact_attempt_and_requested_username() -> Result<(), AuthContractError> {
    let request = AuthRequest::new(IDENTITY, BINDING, &[1], LIMITS)?;
    assert!(matches!(
        AuthResponse::new(BINDING, ProviderVerdict::Verified, None, LIMITS),
        Err(AuthContractError::ResponseShape)
    ));
    for verdict in [
        ProviderVerdict::Unverified,
        ProviderVerdict::Rejected,
        ProviderVerdict::Unavailable,
    ] {
        assert!(matches!(
            AuthResponse::new(BINDING, verdict, Some(IDENTITY), LIMITS),
            Err(AuthContractError::ResponseShape)
        ));
        let response = AuthResponse::new(BINDING, verdict, None, LIMITS)?;
        assert_eq!(
            validate_response(&request, &response),
            Err(AuthContractError::NotProviderVerified)
        );
    }
    for binding in [
        RequestBinding {
            connection_slot: 5,
            ..BINDING
        },
        RequestBinding {
            connection_generation: 3,
            ..BINDING
        },
        RequestBinding {
            attempt: 4,
            ..BINDING
        },
        RequestBinding {
            connection_generation: 1,
            ..BINDING
        },
        RequestBinding {
            attempt: 2,
            ..BINDING
        },
    ] {
        let response =
            AuthResponse::new(binding, ProviderVerdict::Verified, Some(IDENTITY), LIMITS)?;
        assert_eq!(
            validate_response(&request, &response),
            Err(AuthContractError::BindingMismatch)
        );
    }
    for identity in [
        LoginHello {
            name: "A",
            ..IDENTITY
        },
        LoginHello {
            name: "other",
            profile_id: [8; 16],
        },
    ] {
        let response =
            AuthResponse::new(BINDING, ProviderVerdict::Verified, Some(identity), LIMITS)?;
        assert_eq!(
            validate_response(&request, &response),
            Err(AuthContractError::IdentityMismatch)
        );
    }
    let response = AuthResponse::new(BINDING, ProviderVerdict::Verified, Some(IDENTITY), LIMITS)?;
    let checked = validate_response(&request, &response)?;
    assert_eq!(checked.binding(), BINDING);
    assert_eq!(checked.claimed_identity(), IDENTITY);
    assert_eq!(response.binding(), BINDING);
    assert_eq!(response.verdict(), ProviderVerdict::Verified);
    assert_eq!(response.claimed_identity(), Some(IDENTITY));
    assert!(!format!("{checked:?}").contains("profile_id"));
    // Response constructor may have wider limits: validation rechecks request limits.
    let narrow = AuthRequest::new(
        IDENTITY,
        BINDING,
        &[1],
        AuthLimits {
            maximum_name_bytes: 1,
            ..LIMITS
        },
    )?;
    let response = AuthResponse::new(
        BINDING,
        ProviderVerdict::Verified,
        Some(LoginHello {
            name: "aa",
            ..IDENTITY
        }),
        LIMITS,
    )?;
    assert_eq!(
        validate_response(&narrow, &response),
        Err(AuthContractError::NameLimit)
    );
    Ok(())
}

#[test]
fn asserted_provider_completion_never_opens_the_real_login_gate() -> Result<(), String> {
    let mut gate = LoginGate::new(LoginLimits {
        maximum_payload_bytes: 64,
        maximum_array_bytes: 32,
        maximum_rest_bytes: 32,
    })
    .map_err(|error: LoginError| format!("{error:?}"))?;
    let mut payload = vec![1, b'a'];
    payload.extend_from_slice(&[7; 16]);
    let claim = gate
        .receive(0, &payload)
        .map_err(|error| format!("{error:?}"))?;
    let request =
        AuthRequest::new(claim, BINDING, &[1], LIMITS).map_err(|error| format!("{error:?}"))?;
    let returned = LoginHello {
        profile_id: [8; 16],
        ..claim
    };
    let response = AuthResponse::new(BINDING, ProviderVerdict::Verified, Some(returned), LIMITS)
        .map_err(|error| format!("{error:?}"))?;
    let checked = validate_response(&request, &response).map_err(|error| format!("{error:?}"))?;
    assert_eq!(checked.claimed_identity(), returned);
    assert_eq!(
        contract_readiness(ProviderAvailability::Available, all_asserted()),
        ContractReadiness::CallerAssertedContractComplete
    );
    assert_eq!(gate.phase(), LoginPhase::AuthenticationBlocked);
    assert_eq!(
        gate.receive(3, &[]),
        Err(LoginGateError::AuthenticationUnavailable)
    );
    Ok(())
}

#[test]
fn provider_returned_uuid_is_retained_independently_of_claimed_uuid()
-> Result<(), AuthContractError> {
    let request = AuthRequest::new(IDENTITY, BINDING, &[1], LIMITS)?;
    // Synthetic UUID bytes only: no real account or service validation implied.
    for profile_id in [[0; 16], [8; 16], [u8::MAX; 16]] {
        let returned = LoginHello {
            name: IDENTITY.name,
            profile_id,
        };
        let response =
            AuthResponse::new(BINDING, ProviderVerdict::Verified, Some(returned), LIMITS)?;
        let checked = validate_response(&request, &response)?;
        assert_eq!(checked.binding(), BINDING);
        assert_eq!(checked.claimed_identity(), returned);
        assert_eq!(
            checked.claimed_identity().name,
            request.claimed_identity().name
        );
        assert_ne!(
            checked.claimed_identity().profile_id,
            request.claimed_identity().profile_id
        );
        assert_eq!(request.claimed_identity(), IDENTITY);
        assert!(!format!("{checked:?}").contains("profile_id"));
    }
    Ok(())
}
