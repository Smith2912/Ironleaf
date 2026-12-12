//! Pure borrowed configuration payload subset from bounded parent reference facts.
//! No framing, authentication, transition, registry data or component interpretation.
use core::fmt;
use ironleaf_nbt::{
    NbtError, NbtLimits, RootMode, parse_prefix,
    text::{Mutf8Error, Mutf8Limits, ValidationMode, validate_mutf8},
    views::{ValueView, view_exact},
};
use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits, encode_varint},
};

pub const MAXIMUM_IDENTIFIERS: usize = 256;
pub const MAXIMUM_PACKS: usize = 64;
pub const MAXIMUM_REPORT_DETAILS: usize = 32;
pub const MAXIMUM_CUSTOM_CLICK_BYTES: usize = 65_536;
pub const MAXIMUM_CUSTOM_CLICK_NBT_BYTES: usize = 32_768;
pub const MAXIMUM_CUSTOM_CLICK_NBT_DEPTH: usize = 16;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigurationLimits {
    pub maximum_payload_bytes: usize,
    pub maximum_rest_bytes: usize,
    pub maximum_cookie_bytes: usize,
    pub maximum_list_entries: usize,
}
impl ConfigurationLimits {
    pub fn validate(self) -> Result<(), ConfigurationError> {
        if self.maximum_payload_bytes == 0
            || self.maximum_payload_bytes > i32::MAX as usize
            || self.maximum_rest_bytes > self.maximum_payload_bytes
            || self.maximum_cookie_bytes > 5120
            || self.maximum_cookie_bytes > self.maximum_payload_bytes
            || self.maximum_list_entries > MAXIMUM_IDENTIFIERS
        {
            return Err(ConfigurationError::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationError {
    InvalidLimits,
    PayloadLimit,
    RestLimit,
    CookieLimit,
    ListLimit,
    StringLimit,
    InvalidEnum,
    UnknownPacketId(i32),
    UnsupportedComponent,
    InvalidNbt,
    TrailingPayload,
    Wire(WireError),
    Nbt(NbtError),
    Mutf8(Mutf8Error),
    AllocationCapacity,
}
impl From<WireError> for ConfigurationError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}
impl From<NbtError> for ConfigurationError {
    fn from(error: NbtError) -> Self {
        Self::Nbt(error)
    }
}
impl From<Mutf8Error> for ConfigurationError {
    fn from(error: Mutf8Error) -> Self {
        Self::Mutf8(error)
    }
}
fn text<'a>(reader: &mut Reader<'a>, units: usize) -> Result<&'a str, ConfigurationError> {
    Ok(reader.string_utf8(StringLimits {
        maximum_bytes: units * 3,
        maximum_utf16_units: units,
    })?)
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, ConfigurationError> {
    Ok(reader.take(1, 1)?[0] != 0)
}
fn count(reader: &mut Reader<'_>, maximum: usize) -> Result<usize, ConfigurationError> {
    let count = usize::try_from(reader.varint()?)
        .map_err(|_| ConfigurationError::Wire(WireError::NegativeLength))?;
    if count > maximum {
        return Err(ConfigurationError::ListLimit);
    }
    Ok(count)
}
fn exact(reader: &Reader<'_>) -> Result<(), ConfigurationError> {
    if reader.remaining().is_empty() {
        Ok(())
    } else {
        Err(ConfigurationError::TrailingPayload)
    }
}

/// Private validated borrowed string-list body; identifier grammar is unvalidated.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Identifiers<'a> {
    entries: &'a [u8],
    length: usize,
}
impl fmt::Debug for Identifiers<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identifiers")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
impl<'a> Identifiers<'a> {
    pub fn from_encoded(input: &'a [u8], maximum: usize) -> Result<Self, ConfigurationError> {
        if maximum > MAXIMUM_IDENTIFIERS {
            return Err(ConfigurationError::InvalidLimits);
        }
        let mut reader = Reader::new(input);
        let result = read_identifiers(&mut reader, maximum)?;
        exact(&reader)?;
        Ok(result)
    }
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = &'a str> {
        let mut reader = Reader::new(self.entries);
        (0..self.length).filter_map(move |_| text(&mut reader, 32767).ok())
    }
}
fn read_identifiers<'a>(
    reader: &mut Reader<'a>,
    maximum: usize,
) -> Result<Identifiers<'a>, ConfigurationError> {
    let length = count(reader, maximum.min(MAXIMUM_IDENTIFIERS))?;
    let start = reader.remaining();
    for _ in 0..length {
        text(reader, 32767)?;
    }
    Ok(Identifiers {
        entries: &start[..start.len() - reader.remaining().len()],
        length,
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct KnownPack<'a> {
    pub namespace: &'a str,
    pub id: &'a str,
    pub version: &'a str,
}
impl fmt::Debug for KnownPack<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KnownPack").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct KnownPacks<'a> {
    entries: &'a [u8],
    length: usize,
}
impl fmt::Debug for KnownPacks<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KnownPacks")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
fn pack<'a>(reader: &mut Reader<'a>) -> Result<KnownPack<'a>, ConfigurationError> {
    Ok(KnownPack {
        namespace: text(reader, 32767)?,
        id: text(reader, 32767)?,
        version: text(reader, 32767)?,
    })
}
impl<'a> KnownPacks<'a> {
    pub fn from_encoded(input: &'a [u8], maximum: usize) -> Result<Self, ConfigurationError> {
        if maximum > MAXIMUM_PACKS {
            return Err(ConfigurationError::InvalidLimits);
        }
        let mut reader = Reader::new(input);
        let result = read_packs(&mut reader, maximum)?;
        exact(&reader)?;
        Ok(result)
    }
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = KnownPack<'a>> {
        let mut reader = Reader::new(self.entries);
        (0..self.length).filter_map(move |_| pack(&mut reader).ok())
    }
}
fn read_packs<'a>(
    reader: &mut Reader<'a>,
    maximum: usize,
) -> Result<KnownPacks<'a>, ConfigurationError> {
    let length = count(reader, maximum.min(MAXIMUM_PACKS))?;
    let start = reader.remaining();
    for _ in 0..length {
        pack(reader)?;
    }
    Ok(KnownPacks {
        entries: &start[..start.len() - reader.remaining().len()],
        length,
    })
}

fn validate_nbt_mutf8(value: ValueView<'_>) -> Result<(), ConfigurationError> {
    let mutf8_check = |bytes: &[u8]| -> Result<(), ConfigurationError> {
        validate_mutf8(
            bytes,
            Mutf8Limits {
                maximum_bytes: bytes.len(),
                maximum_utf16_units: bytes.len(),
            },
            ValidationMode::DataInputCompatible,
        )?;
        Ok(())
    };
    match value {
        ValueView::String(bytes) => mutf8_check(bytes)?,
        ValueView::Compound(compound) => {
            for entry in compound.entries() {
                let entry = entry?;
                mutf8_check(entry.name)?;
                validate_nbt_mutf8(entry.value)?;
            }
        }
        ValueView::List(list) => {
            for elem in list.iter() {
                validate_nbt_mutf8(elem?)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn config_nbt_limits(maximum_bytes: usize, maximum_depth: usize) -> NbtLimits {
    NbtLimits {
        maximum_bytes,
        maximum_depth,
        maximum_tags: 4096,
        maximum_collection_length: 1024,
        maximum_string_bytes: 32767,
    }
}

/// Borrowed validated unnamed network NBT tag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConfigNbt<'a> {
    bytes: &'a [u8],
    tag: u8,
}
impl fmt::Debug for ConfigNbt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigNbt")
            .field("tag", &self.tag)
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}
impl<'a> ConfigNbt<'a> {
    pub fn from_encoded(input: &'a [u8], maximum_bytes: usize) -> Result<Self, ConfigurationError> {
        Self::from_encoded_bounded(input, maximum_bytes, 32, false, false)
    }

    pub fn from_encoded_component(
        input: &'a [u8],
        maximum_bytes: usize,
    ) -> Result<Self, ConfigurationError> {
        Self::from_encoded_bounded(input, maximum_bytes, 32, false, true)
    }

    pub fn from_encoded_compound(
        input: &'a [u8],
        maximum_bytes: usize,
    ) -> Result<Self, ConfigurationError> {
        Self::from_encoded_bounded(input, maximum_bytes, 32, true, false)
    }

    fn from_encoded_bounded(
        input: &'a [u8],
        maximum_bytes: usize,
        maximum_depth: usize,
        require_compound: bool,
        component_only: bool,
    ) -> Result<Self, ConfigurationError> {
        if input.len() > maximum_bytes {
            return Err(ConfigurationError::PayloadLimit);
        }
        let mut reader = Reader::new(input);
        let nbt = read_nbt(
            &mut reader,
            maximum_bytes,
            maximum_depth,
            require_compound,
            component_only,
        )?;
        exact(&reader)?;
        Ok(nbt)
    }

    pub fn bytes(self) -> &'a [u8] {
        self.bytes
    }

    pub fn root_tag(self) -> u8 {
        self.tag
    }
}

fn read_nbt<'a>(
    reader: &mut Reader<'a>,
    maximum_bytes: usize,
    maximum_depth: usize,
    require_compound: bool,
    component_only: bool,
) -> Result<ConfigNbt<'a>, ConfigurationError> {
    let rem = reader.remaining();
    let cap = rem.len().min(maximum_bytes);
    let window = &rem[..cap];
    let nbt_limits = config_nbt_limits(cap, maximum_depth);
    let parsed = parse_prefix(window, RootMode::UnnamedNetwork, nbt_limits)?;
    if require_compound && parsed.tag_id != 0x0a {
        return Err(ConfigurationError::InvalidNbt);
    }
    if component_only && !matches!(parsed.tag_id, 0x08..=0x0a) {
        return Err(ConfigurationError::InvalidNbt);
    }
    let bytes = &window[..parsed.consumed];
    let view = view_exact(bytes, RootMode::UnnamedNetwork, nbt_limits)?;
    validate_nbt_mutf8(view.value)?;
    reader.take(parsed.consumed, parsed.consumed)?;
    Ok(ConfigNbt {
        bytes,
        tag: parsed.tag_id,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReportDetail<'a> {
    pub title: &'a str,
    pub description: &'a str,
}
impl fmt::Debug for ReportDetail<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReportDetail").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReportDetails<'a> {
    entries: &'a [u8],
    length: usize,
}
impl fmt::Debug for ReportDetails<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReportDetails")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
fn report_detail<'a>(reader: &mut Reader<'a>) -> Result<ReportDetail<'a>, ConfigurationError> {
    Ok(ReportDetail {
        title: text(reader, 128)?,
        description: text(reader, 4096)?,
    })
}
impl<'a> ReportDetails<'a> {
    pub fn from_encoded(input: &'a [u8], maximum: usize) -> Result<Self, ConfigurationError> {
        if maximum > MAXIMUM_REPORT_DETAILS {
            return Err(ConfigurationError::InvalidLimits);
        }
        let mut reader = Reader::new(input);
        let result = read_report_details(&mut reader, maximum)?;
        exact(&reader)?;
        Ok(result)
    }
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = ReportDetail<'a>> {
        let mut reader = Reader::new(self.entries);
        (0..self.length).filter_map(move |_| report_detail(&mut reader).ok())
    }
}
fn read_report_details<'a>(
    reader: &mut Reader<'a>,
    maximum: usize,
) -> Result<ReportDetails<'a>, ConfigurationError> {
    let length = count(reader, maximum.min(MAXIMUM_REPORT_DETAILS))?;
    let start = reader.remaining();
    for _ in 0..length {
        report_detail(reader)?;
    }
    Ok(ReportDetails {
        entries: &start[..start.len() - reader.remaining().len()],
        length,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerLinkLabel<'a> {
    Known(i32),
    Custom(ConfigNbt<'a>),
}
impl fmt::Debug for ServerLinkLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerLinkLabel").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ServerLinkEntry<'a> {
    pub label: ServerLinkLabel<'a>,
    pub link: &'a str,
}
impl fmt::Debug for ServerLinkEntry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerLinkEntry").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ServerLinks<'a> {
    entries: &'a [u8],
    length: usize,
}
impl fmt::Debug for ServerLinks<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerLinks")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}
fn server_link_entry<'a>(
    reader: &mut Reader<'a>,
    maximum_nbt_bytes: usize,
) -> Result<ServerLinkEntry<'a>, ConfigurationError> {
    let is_known = boolean(reader)?;
    let label = if is_known {
        ServerLinkLabel::Known(enum_value(reader.varint()?, 9)?)
    } else {
        ServerLinkLabel::Custom(read_nbt(reader, maximum_nbt_bytes, 32, false, true)?)
    };
    let link = text(reader, 32767)?;
    Ok(ServerLinkEntry { label, link })
}
impl<'a> ServerLinks<'a> {
    pub fn from_encoded(
        input: &'a [u8],
        maximum_entries: usize,
        maximum_nbt_bytes: usize,
    ) -> Result<Self, ConfigurationError> {
        if maximum_entries > MAXIMUM_IDENTIFIERS {
            return Err(ConfigurationError::InvalidLimits);
        }
        let mut reader = Reader::new(input);
        let result = read_server_links(&mut reader, maximum_entries, maximum_nbt_bytes)?;
        exact(&reader)?;
        Ok(result)
    }
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = ServerLinkEntry<'a>> {
        let mut reader = Reader::new(self.entries);
        let limit = self.entries.len();
        (0..self.length).filter_map(move |_| server_link_entry(&mut reader, limit).ok())
    }
}
fn read_server_links<'a>(
    reader: &mut Reader<'a>,
    maximum_entries: usize,
    maximum_nbt_bytes: usize,
) -> Result<ServerLinks<'a>, ConfigurationError> {
    let length = count(reader, maximum_entries.min(MAXIMUM_IDENTIFIERS))?;
    let start = reader.remaining();
    for _ in 0..length {
        server_link_entry(reader, maximum_nbt_bytes)?;
    }
    Ok(ServerLinks {
        entries: &start[..start.len() - reader.remaining().len()],
        length,
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ClientInformation<'a> {
    pub language: &'a str,
    pub view_distance: i8,
    pub chat_visibility: i32,
    pub chat_colors: bool,
    pub model_customization: u8,
    pub main_hand: i32,
    pub text_filtering: bool,
    pub allows_listing: bool,
    pub particles: i32,
}
impl fmt::Debug for ClientInformation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientInformation").finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerboundConfiguration<'a> {
    ClientInformation(ClientInformation<'a>),
    CookieResponse {
        key: &'a str,
        payload: Option<&'a [u8]>,
    },
    CustomPayload {
        identifier: &'a str,
        payload: &'a [u8],
    },
    FinishAcknowledged,
    KeepAlive(i64),
    Pong(i32),
    ResourcePackResult {
        id: [u8; 16],
        status: i32,
    },
    KnownPacks(KnownPacks<'a>),
    CustomClickAction {
        id: &'a str,
        payload: Option<ConfigNbt<'a>>,
    },
    AcceptConduct,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClientboundConfiguration<'a> {
    CookieRequest {
        key: &'a str,
    },
    CustomPayload {
        identifier: &'a str,
        payload: &'a [u8],
    },
    Disconnect {
        reason: ConfigNbt<'a>,
    },
    Finish,
    KeepAlive(i64),
    Ping(i32),
    ResetChat,
    ResourcePackPop {
        id: Option<[u8; 16]>,
    },
    ResourcePackPush {
        id: [u8; 16],
        url: &'a str,
        hash: &'a str,
        required: bool,
        prompt: Option<ConfigNbt<'a>>,
    },
    PostEffects(Identifiers<'a>),
    StoreCookie {
        key: &'a str,
        payload: &'a [u8],
    },
    Transfer {
        host: &'a str,
        port: i32,
    },
    Features(Identifiers<'a>),
    KnownPacks(KnownPacks<'a>),
    CustomReportDetails(ReportDetails<'a>),
    ServerLinks(ServerLinks<'a>),
    ClearDialog,
    ShowDialog {
        dialog: ConfigNbt<'a>,
    },
    Conduct {
        text: &'a str,
    },
}
impl ServerboundConfiguration<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::ClientInformation(_) => 0,
            Self::CookieResponse { .. } => 1,
            Self::CustomPayload { .. } => 2,
            Self::FinishAcknowledged => 3,
            Self::KeepAlive(_) => 4,
            Self::Pong(_) => 5,
            Self::ResourcePackResult { .. } => 6,
            Self::KnownPacks(_) => 7,
            Self::CustomClickAction { .. } => 8,
            Self::AcceptConduct => 9,
        }
    }
}
impl ClientboundConfiguration<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::CookieRequest { .. } => 0,
            Self::CustomPayload { .. } => 1,
            Self::Disconnect { .. } => 2,
            Self::Finish => 3,
            Self::KeepAlive(_) => 4,
            Self::Ping(_) => 5,
            Self::ResetChat => 6,
            Self::ResourcePackPop { .. } => 8,
            Self::ResourcePackPush { .. } => 9,
            Self::PostEffects(_) => 0x0a,
            Self::StoreCookie { .. } => 0x0b,
            Self::Transfer { .. } => 0x0c,
            Self::Features(_) => 0x0d,
            Self::KnownPacks(_) => 0x0f,
            Self::CustomReportDetails(_) => 0x10,
            Self::ServerLinks(_) => 0x11,
            Self::ClearDialog => 0x12,
            Self::ShowDialog { .. } => 0x13,
            Self::Conduct { .. } => 0x14,
        }
    }
}
impl fmt::Debug for ServerboundConfiguration<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerboundConfiguration")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}
impl fmt::Debug for ClientboundConfiguration<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientboundConfiguration")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}
fn begin(payload: &[u8], limits: ConfigurationLimits) -> Result<Reader<'_>, ConfigurationError> {
    limits.validate()?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(ConfigurationError::PayloadLimit);
    }
    Ok(Reader::new(payload))
}
fn enum_value(value: i32, maximum: i32) -> Result<i32, ConfigurationError> {
    if (0..=maximum).contains(&value) {
        Ok(value)
    } else {
        Err(ConfigurationError::InvalidEnum)
    }
}
fn array<'a>(reader: &mut Reader<'a>, maximum: usize) -> Result<&'a [u8], ConfigurationError> {
    let length = usize::try_from(reader.varint()?)
        .map_err(|_| ConfigurationError::Wire(WireError::NegativeLength))?;
    if length > maximum {
        return Err(ConfigurationError::CookieLimit);
    }
    Ok(reader.take(length, maximum)?)
}
fn rest<'a>(reader: &mut Reader<'a>, maximum: usize) -> Result<&'a [u8], ConfigurationError> {
    let length = reader.remaining().len();
    if length > maximum {
        return Err(ConfigurationError::RestLimit);
    }
    Ok(reader.take(length, maximum)?)
}
fn read_client_information<'a>(
    reader: &mut Reader<'a>,
) -> Result<ClientInformation<'a>, ConfigurationError> {
    Ok(ClientInformation {
        language: text(reader, 16)?,
        view_distance: reader.take(1, 1)?[0] as i8,
        chat_visibility: enum_value(reader.varint()?, 2)?,
        chat_colors: boolean(reader)?,
        model_customization: reader.take(1, 1)?[0],
        main_hand: enum_value(reader.varint()?, 1)?,
        text_filtering: boolean(reader)?,
        allows_listing: boolean(reader)?,
        particles: enum_value(reader.varint()?, 2)?,
    })
}

/// Shared Configuration/Play settings body. Strings are borrowed and bounded;
/// exact consumption includes the final particles enum. No state is installed.
pub fn decode_client_information(
    payload: &[u8],
    limits: ConfigurationLimits,
) -> Result<ClientInformation<'_>, ConfigurationError> {
    let mut reader = begin(payload, limits)?;
    let info = read_client_information(&mut reader)?;
    exact(&reader)?;
    Ok(info)
}

pub fn decode_serverbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: ConfigurationLimits,
) -> Result<ServerboundConfiguration<'a>, ConfigurationError> {
    let mut reader = begin(payload, limits)?;
    let packet = match id {
        0 => ServerboundConfiguration::ClientInformation(read_client_information(&mut reader)?),
        1 => ServerboundConfiguration::CookieResponse {
            key: text(&mut reader, 32767)?,
            payload: if boolean(&mut reader)? {
                Some(array(&mut reader, limits.maximum_cookie_bytes)?)
            } else {
                None
            },
        },
        2 => ServerboundConfiguration::CustomPayload {
            identifier: text(&mut reader, 32767)?,
            payload: rest(&mut reader, limits.maximum_rest_bytes)?,
        },
        3 => ServerboundConfiguration::FinishAcknowledged,
        4 => ServerboundConfiguration::KeepAlive(reader.i64_be()?),
        5 => ServerboundConfiguration::Pong(reader.i32_be()?),
        6 => {
            let bytes = reader.take(16, 16)?;
            let mut id = [0; 16];
            id.copy_from_slice(bytes);
            ServerboundConfiguration::ResourcePackResult {
                id,
                status: enum_value(reader.varint()?, 7)?,
            }
        }
        7 => ServerboundConfiguration::KnownPacks(read_packs(
            &mut reader,
            limits.maximum_list_entries,
        )?),
        8 => {
            let id = text(&mut reader, 32767)?;
            let inner_len = usize::try_from(reader.varint()?)
                .map_err(|_| ConfigurationError::Wire(WireError::NegativeLength))?;
            if inner_len > MAXIMUM_CUSTOM_CLICK_BYTES {
                return Err(ConfigurationError::PayloadLimit);
            }
            let inner_bytes = reader.take(inner_len, MAXIMUM_CUSTOM_CLICK_BYTES)?;
            let mut inner = Reader::new(inner_bytes);
            let first = inner.remaining().first().copied();
            let payload = match first {
                None => return Err(ConfigurationError::Wire(WireError::Incomplete)),
                Some(0x00) => {
                    inner.take(1, 1)?;
                    None
                }
                Some(_) => Some(read_nbt(
                    &mut inner,
                    MAXIMUM_CUSTOM_CLICK_NBT_BYTES.min(limits.maximum_payload_bytes),
                    MAXIMUM_CUSTOM_CLICK_NBT_DEPTH,
                    false,
                    false,
                )?),
            };
            exact(&inner)?;
            ServerboundConfiguration::CustomClickAction { id, payload }
        }
        9 => ServerboundConfiguration::AcceptConduct,
        _ => return Err(ConfigurationError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    Ok(packet)
}
pub fn decode_clientbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: ConfigurationLimits,
) -> Result<ClientboundConfiguration<'a>, ConfigurationError> {
    let mut reader = begin(payload, limits)?;
    let packet = match id {
        0 => ClientboundConfiguration::CookieRequest {
            key: text(&mut reader, 32767)?,
        },
        1 => ClientboundConfiguration::CustomPayload {
            identifier: text(&mut reader, 32767)?,
            payload: rest(&mut reader, limits.maximum_rest_bytes)?,
        },
        2 => ClientboundConfiguration::Disconnect {
            reason: read_nbt(&mut reader, limits.maximum_payload_bytes, 32, false, true)?,
        },
        3 => ClientboundConfiguration::Finish,
        4 => ClientboundConfiguration::KeepAlive(reader.i64_be()?),
        5 => ClientboundConfiguration::Ping(reader.i32_be()?),
        6 => ClientboundConfiguration::ResetChat,
        8 => ClientboundConfiguration::ResourcePackPop {
            id: if boolean(&mut reader)? {
                let bytes = reader.take(16, 16)?;
                let mut uuid = [0; 16];
                uuid.copy_from_slice(bytes);
                Some(uuid)
            } else {
                None
            },
        },
        9 => {
            let bytes = reader.take(16, 16)?;
            let mut uuid = [0; 16];
            uuid.copy_from_slice(bytes);
            let url = text(&mut reader, 32767)?;
            let hash = text(&mut reader, 40)?;
            let required = boolean(&mut reader)?;
            let prompt = if boolean(&mut reader)? {
                Some(read_nbt(
                    &mut reader,
                    limits.maximum_payload_bytes,
                    32,
                    false,
                    true,
                )?)
            } else {
                None
            };
            ClientboundConfiguration::ResourcePackPush {
                id: uuid,
                url,
                hash,
                required,
                prompt,
            }
        }
        0x0a => ClientboundConfiguration::PostEffects(read_identifiers(
            &mut reader,
            limits.maximum_list_entries,
        )?),
        0x0b => ClientboundConfiguration::StoreCookie {
            key: text(&mut reader, 32767)?,
            payload: array(&mut reader, limits.maximum_cookie_bytes)?,
        },
        0x0c => ClientboundConfiguration::Transfer {
            host: text(&mut reader, 32767)?,
            port: reader.varint()?,
        },
        0x0d => ClientboundConfiguration::Features(read_identifiers(
            &mut reader,
            limits.maximum_list_entries,
        )?),
        0x0f => ClientboundConfiguration::KnownPacks(read_packs(
            &mut reader,
            limits.maximum_list_entries,
        )?),
        0x10 => ClientboundConfiguration::CustomReportDetails(read_report_details(
            &mut reader,
            limits.maximum_list_entries,
        )?),
        0x11 => ClientboundConfiguration::ServerLinks(read_server_links(
            &mut reader,
            limits.maximum_list_entries,
            limits.maximum_payload_bytes,
        )?),
        0x12 => ClientboundConfiguration::ClearDialog,
        0x13 => ClientboundConfiguration::ShowDialog {
            dialog: read_nbt(&mut reader, limits.maximum_payload_bytes, 32, true, false)?,
        },
        0x14 => ClientboundConfiguration::Conduct {
            text: text(&mut reader, 32767)?,
        },
        _ => return Err(ConfigurationError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    Ok(packet)
}

struct Sink<'a> {
    output: Option<&'a mut Vec<u8>>,
    length: usize,
    maximum: usize,
}
impl Sink<'_> {
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), ConfigurationError> {
        let length = self
            .length
            .checked_add(bytes.len())
            .ok_or(ConfigurationError::PayloadLimit)?;
        if length > self.maximum {
            return Err(ConfigurationError::PayloadLimit);
        }
        if let Some(output) = self.output.as_mut() {
            output.extend_from_slice(bytes);
        }
        self.length = length;
        Ok(())
    }
    fn varint(&mut self, value: i32) -> Result<(), ConfigurationError> {
        let (bytes, n) = encode_varint(value);
        self.bytes(&bytes[..n])
    }
    fn boolean(&mut self, value: bool) -> Result<(), ConfigurationError> {
        self.bytes(&[u8::from(value)])
    }
    fn text(&mut self, text: &str, units: usize) -> Result<(), ConfigurationError> {
        if text.len() > units * 3 {
            return Err(ConfigurationError::StringLimit);
        }
        let mut available = units;
        for c in text.chars() {
            available = available
                .checked_sub(c.len_utf16())
                .ok_or(ConfigurationError::StringLimit)?;
        }
        self.varint(i32::try_from(text.len()).map_err(|_| ConfigurationError::StringLimit)?)?;
        self.bytes(text.as_bytes())
    }
    fn array(&mut self, bytes: &[u8], maximum: usize) -> Result<(), ConfigurationError> {
        if bytes.len() > maximum {
            return Err(ConfigurationError::CookieLimit);
        }
        self.varint(i32::try_from(bytes.len()).map_err(|_| ConfigurationError::CookieLimit)?)?;
        self.bytes(bytes)
    }
    fn rest(&mut self, bytes: &[u8], maximum: usize) -> Result<(), ConfigurationError> {
        if bytes.len() > maximum {
            return Err(ConfigurationError::RestLimit);
        }
        self.bytes(bytes)
    }
    fn identifiers(
        &mut self,
        list: Identifiers<'_>,
        maximum: usize,
    ) -> Result<(), ConfigurationError> {
        if list.len() > maximum {
            return Err(ConfigurationError::ListLimit);
        }
        self.varint(list.len() as i32)?;
        for entry in list.iter() {
            self.text(entry, 32767)?;
        }
        Ok(())
    }
    fn packs(&mut self, list: KnownPacks<'_>, maximum: usize) -> Result<(), ConfigurationError> {
        if list.len() > maximum.min(MAXIMUM_PACKS) {
            return Err(ConfigurationError::ListLimit);
        }
        self.varint(list.len() as i32)?;
        for entry in list.iter() {
            self.text(entry.namespace, 32767)?;
            self.text(entry.id, 32767)?;
            self.text(entry.version, 32767)?;
        }
        Ok(())
    }
}
fn encode(
    limits: ConfigurationLimits,
    render: impl Fn(&mut Sink<'_>) -> Result<(), ConfigurationError>,
) -> Result<Vec<u8>, ConfigurationError> {
    limits.validate()?;
    let mut count = Sink {
        output: None,
        length: 0,
        maximum: limits.maximum_payload_bytes,
    };
    render(&mut count)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| ConfigurationError::AllocationCapacity)?;
    let mut fill = Sink {
        output: Some(&mut output),
        length: 0,
        maximum: limits.maximum_payload_bytes,
    };
    render(&mut fill)?;
    Ok(output)
}
/// Payload only; packet ID and frame prefix are excluded.
pub fn encode_serverbound(
    packet: &ServerboundConfiguration<'_>,
    limits: ConfigurationLimits,
) -> Result<Vec<u8>, ConfigurationError> {
    encode(limits, |sink| match packet {
        ServerboundConfiguration::ClientInformation(info) => {
            sink.text(info.language, 16)?;
            sink.bytes(&[info.view_distance as u8])?;
            sink.varint(enum_value(info.chat_visibility, 2)?)?;
            sink.boolean(info.chat_colors)?;
            sink.bytes(&[info.model_customization])?;
            sink.varint(enum_value(info.main_hand, 1)?)?;
            sink.boolean(info.text_filtering)?;
            sink.boolean(info.allows_listing)?;
            sink.varint(enum_value(info.particles, 2)?)
        }
        ServerboundConfiguration::CookieResponse { key, payload } => {
            sink.text(key, 32767)?;
            sink.boolean(payload.is_some())?;
            if let Some(bytes) = payload {
                sink.array(bytes, limits.maximum_cookie_bytes)?;
            }
            Ok(())
        }
        ServerboundConfiguration::CustomPayload {
            identifier,
            payload,
        } => {
            sink.text(identifier, 32767)?;
            sink.rest(payload, limits.maximum_rest_bytes)
        }
        ServerboundConfiguration::FinishAcknowledged | ServerboundConfiguration::AcceptConduct => {
            Ok(())
        }
        ServerboundConfiguration::KeepAlive(value) => sink.bytes(&value.to_be_bytes()),
        ServerboundConfiguration::Pong(value) => sink.bytes(&value.to_be_bytes()),
        ServerboundConfiguration::ResourcePackResult { id, status } => {
            sink.bytes(id)?;
            sink.varint(enum_value(*status, 7)?)
        }
        ServerboundConfiguration::KnownPacks(packs) => {
            sink.packs(*packs, limits.maximum_list_entries)
        }
        ServerboundConfiguration::CustomClickAction { id, payload } => {
            sink.text(id, 32767)?;
            match payload {
                None => {
                    sink.varint(1)?;
                    sink.bytes(&[0x00])
                }
                Some(nbt) => {
                    let validated = ConfigNbt::from_encoded_bounded(
                        nbt.bytes(),
                        MAXIMUM_CUSTOM_CLICK_NBT_BYTES.min(limits.maximum_payload_bytes),
                        MAXIMUM_CUSTOM_CLICK_NBT_DEPTH,
                        false,
                        false,
                    )?;
                    if validated.bytes().len() > MAXIMUM_CUSTOM_CLICK_BYTES {
                        return Err(ConfigurationError::PayloadLimit);
                    }
                    sink.varint(
                        i32::try_from(validated.bytes().len())
                            .map_err(|_| ConfigurationError::PayloadLimit)?,
                    )?;
                    sink.bytes(validated.bytes())
                }
            }
        }
    })
}
/// Payload only; packet ID and frame prefix are excluded.
pub fn encode_clientbound(
    packet: &ClientboundConfiguration<'_>,
    limits: ConfigurationLimits,
) -> Result<Vec<u8>, ConfigurationError> {
    encode(limits, |sink| match packet {
        ClientboundConfiguration::CookieRequest { key } => sink.text(key, 32767),
        ClientboundConfiguration::CustomPayload {
            identifier,
            payload,
        } => {
            sink.text(identifier, 32767)?;
            sink.rest(payload, limits.maximum_rest_bytes)
        }
        ClientboundConfiguration::Disconnect { reason } => {
            let validated =
                ConfigNbt::from_encoded_component(reason.bytes(), limits.maximum_payload_bytes)?;
            sink.bytes(validated.bytes())
        }
        ClientboundConfiguration::Finish
        | ClientboundConfiguration::ResetChat
        | ClientboundConfiguration::ClearDialog => Ok(()),
        ClientboundConfiguration::KeepAlive(value) => sink.bytes(&value.to_be_bytes()),
        ClientboundConfiguration::Ping(value) => sink.bytes(&value.to_be_bytes()),
        ClientboundConfiguration::ResourcePackPop { id } => {
            sink.boolean(id.is_some())?;
            if let Some(uuid) = id {
                sink.bytes(uuid)?;
            }
            Ok(())
        }
        ClientboundConfiguration::ResourcePackPush {
            id,
            url,
            hash,
            required,
            prompt,
        } => {
            sink.bytes(id)?;
            sink.text(url, 32767)?;
            sink.text(hash, 40)?;
            sink.boolean(*required)?;
            sink.boolean(prompt.is_some())?;
            if let Some(comp) = prompt {
                let validated =
                    ConfigNbt::from_encoded_component(comp.bytes(), limits.maximum_payload_bytes)?;
                sink.bytes(validated.bytes())?;
            }
            Ok(())
        }
        ClientboundConfiguration::PostEffects(list) | ClientboundConfiguration::Features(list) => {
            sink.identifiers(*list, limits.maximum_list_entries)
        }
        ClientboundConfiguration::StoreCookie { key, payload } => {
            sink.text(key, 32767)?;
            sink.array(payload, limits.maximum_cookie_bytes)
        }
        ClientboundConfiguration::Transfer { host, port } => {
            sink.text(host, 32767)?;
            sink.varint(*port)
        }
        ClientboundConfiguration::KnownPacks(packs) => {
            sink.packs(*packs, limits.maximum_list_entries)
        }
        ClientboundConfiguration::CustomReportDetails(details) => {
            if details.len() > limits.maximum_list_entries.min(MAXIMUM_REPORT_DETAILS) {
                return Err(ConfigurationError::ListLimit);
            }
            sink.varint(details.len() as i32)?;
            for entry in details.iter() {
                sink.text(entry.title, 128)?;
                sink.text(entry.description, 4096)?;
            }
            Ok(())
        }
        ClientboundConfiguration::ServerLinks(links) => {
            if links.len() > limits.maximum_list_entries.min(MAXIMUM_IDENTIFIERS) {
                return Err(ConfigurationError::ListLimit);
            }
            sink.varint(links.len() as i32)?;
            for entry in links.iter() {
                match entry.label {
                    ServerLinkLabel::Known(kind) => {
                        sink.boolean(true)?;
                        sink.varint(enum_value(kind, 9)?)?;
                    }
                    ServerLinkLabel::Custom(comp) => {
                        let validated = ConfigNbt::from_encoded_component(
                            comp.bytes(),
                            limits.maximum_payload_bytes,
                        )?;
                        sink.boolean(false)?;
                        sink.bytes(validated.bytes())?;
                    }
                }
                sink.text(entry.link, 32767)?;
            }
            Ok(())
        }
        ClientboundConfiguration::ShowDialog { dialog } => {
            let validated =
                ConfigNbt::from_encoded_compound(dialog.bytes(), limits.maximum_payload_bytes)?;
            sink.bytes(validated.bytes())
        }
        ClientboundConfiguration::Conduct { text } => sink.text(text, 32767),
    })
}
const _: () = assert!(core::mem::size_of::<ServerboundConfiguration<'static>>() <= 256);
const _: () = assert!(core::mem::size_of::<ClientboundConfiguration<'static>>() <= 256);
