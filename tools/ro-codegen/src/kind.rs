//! The kinds of records and entries, and how each is identified.

use toml::{Table, Value};

use crate::model::Cond;

/// Everything that has a key: the records and the entries of their lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Enum,
    EnumValue,
    Struct,
    StructField,
    TcpOpcode,
    TcpMessage,
    TcpField,
    UdpClass,
    RepField,
    Rpc,
    RpcParam,
    Nmt,
    NmtParam,
    SocketService,
    SocketQuery,
    SocketEvent,
    SocketParam,
    Packet,
    PacketField,
    Constant,
    Fact,
    Endpoint,
    HttpObject,
    HttpField,
}

impl Kind {
    /// The kind of the records in the top-level table `[[name]]`.
    pub fn of_table(name: &str) -> Option<Self> {
        Some(match name {
            "enum" => Self::Enum,
            "struct" => Self::Struct,
            "opcode" => Self::TcpOpcode,
            "class" => Self::UdpClass,
            "rpc" => Self::Rpc,
            "nmt" => Self::Nmt,
            "socketio_service" => Self::SocketService,
            "socketio_event" => Self::SocketEvent,
            "packet" => Self::Packet,
            "constant" => Self::Constant,
            "fact" => Self::Fact,
            "endpoint" => Self::Endpoint,
            "http_object" => Self::HttpObject,
            _ => return None,
        })
    }

    /// The name used in findings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Enum => "enum",
            Self::EnumValue => "enum_value",
            Self::Struct => "struct",
            Self::StructField => "struct_field",
            Self::TcpOpcode => "tcp_opcode",
            Self::TcpMessage => "tcp_message",
            Self::TcpField => "tcp_field",
            Self::UdpClass => "udp_class",
            Self::RepField => "rep_field",
            Self::Rpc => "rpc",
            Self::RpcParam => "rpc_param",
            Self::Nmt => "nmt",
            Self::NmtParam => "nmt_param",
            Self::SocketService => "socketio_service",
            Self::SocketQuery => "socketio_query",
            Self::SocketEvent => "socketio_event",
            Self::SocketParam => "socketio_param",
            Self::Packet => "packet",
            Self::PacketField => "packet_field",
            Self::Constant => "constant",
            Self::Fact => "fact",
            Self::Endpoint => "endpoint",
            Self::HttpObject => "http_object",
            Self::HttpField => "http_field",
        }
    }

    /// The list of keyed entries inside this kind, if there is one.
    pub fn list(self) -> Option<(&'static str, Self)> {
        match self {
            Self::Enum => Some(("values", Self::EnumValue)),
            Self::Struct => Some(("fields", Self::StructField)),
            Self::TcpOpcode => Some(("sub_opcodes", Self::TcpMessage)),
            Self::TcpMessage | Self::TcpField => Some(("fields", Self::TcpField)),
            Self::UdpClass => Some(("fields", Self::RepField)),
            Self::Rpc => Some(("params", Self::RpcParam)),
            Self::Nmt => Some(("params", Self::NmtParam)),
            Self::SocketService => Some(("handshake_query", Self::SocketQuery)),
            Self::SocketEvent => Some(("params", Self::SocketParam)),
            Self::Packet => Some(("fields", Self::PacketField)),
            Self::HttpObject => Some(("fields", Self::HttpField)),
            _ => None,
        }
    }

    /// The names of the keys that identify an entry.
    pub fn key_names(self) -> &'static [&'static str] {
        match self {
            Self::TcpOpcode => &["id"],
            Self::TcpMessage => &["sub_id", "direction", "when"],
            Self::Rpc => &["class", "name"],
            Self::Fact => &["key"],
            Self::SocketEvent => &["service", "direction", "name"],
            _ => &["name"],
        }
    }

    /// The keys whose values vary by build.
    pub fn build_keys(self) -> &'static [&'static str] {
        match self {
            Self::UdpClass => &["checksum", "net_field_count"],
            Self::RepField => &["handle", "absent"],
            Self::TcpField => &["absent"],
            Self::Rpc => &["index"],
            _ => &[],
        }
    }

    /// Whether an entry without `source` can have its own `status`.
    pub fn has_status(self) -> bool {
        !self.has_meta() && self != Self::EnumValue
    }

    /// Whether `source` and `status` are mandatory.
    pub fn has_meta(self) -> bool {
        match self {
            Self::EnumValue
            | Self::StructField
            | Self::TcpField
            | Self::RepField
            | Self::RpcParam
            | Self::NmtParam
            | Self::PacketField
            | Self::SocketQuery
            | Self::SocketParam
            | Self::HttpField => false,
            Self::Enum
            | Self::Struct
            | Self::TcpOpcode
            | Self::TcpMessage
            | Self::UdpClass
            | Self::Rpc
            | Self::Nmt
            | Self::SocketService
            | Self::SocketEvent
            | Self::Packet
            | Self::Constant
            | Self::Fact
            | Self::Endpoint
            | Self::HttpObject => true,
        }
    }

    /// The key of an entry, or what is wrong with it.
    pub fn key(self, entry: &Table) -> Result<String, String> {
        match self {
            Self::TcpOpcode => Ok(opcode_key(int(entry, "id")?)),
            Self::TcpMessage => {
                let sub_id = match entry.contains_key("sub_id") {
                    true => Some(int(entry, "sub_id")?),
                    false => None,
                };
                let when = match entry.contains_key("when") {
                    true => Some(Cond::parse(text(entry, "when")?).map_err(|e| e.to_string())?),
                    false => None,
                };
                Ok(message_key(
                    sub_id,
                    text(entry, "direction")?,
                    when.as_ref(),
                ))
            }
            Self::Rpc => Ok(rpc_key(text(entry, "class")?, text(entry, "name")?)),
            Self::Fact => text(entry, "key").map(str::to_owned),
            Self::SocketEvent => Ok(event_key(
                text(entry, "service")?,
                text(entry, "direction")?,
                text(entry, "name")?,
            )),
            _ => text(entry, "name").map(str::to_owned),
        }
    }
}

/// Key of an opcode in findings, for example `0x12`.
pub(crate) fn opcode_key(id: i64) -> String {
    format!("{id:#04x}")
}

/// Key of a message within its opcode, for example `0x01 s2c` or `- s2c when kind == 1`.
pub(crate) fn message_key(sub_id: Option<i64>, direction: &str, when: Option<&Cond>) -> String {
    let sub_id = sub_id.map_or_else(|| "-".to_owned(), |id| format!("{id:#04x}"));
    match when {
        Some(when) => format!("{sub_id} {direction} when {when}"),
        None => format!("{sub_id} {direction}"),
    }
}

/// Key of a Socket.IO event, for example `clan.c2s.get_server`.
pub(crate) fn event_key(service: &str, direction: &str, name: &str) -> String {
    format!("{service}.{direction}.{name}")
}

/// Key of an RPC.
pub(crate) fn rpc_key(class: &str, name: &str) -> String {
    format!("{class}.{name}")
}

/// A string value of an entry, or what is wrong with it.
pub(crate) fn text<'a>(entry: &'a Table, key: &str) -> Result<&'a str, String> {
    entry
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the key `{key}` is missing or not a string"))
}

fn int(entry: &Table, key: &str) -> Result<i64, String> {
    entry
        .get(key)
        .and_then(Value::as_integer)
        .ok_or_else(|| format!("the key `{key}` is missing or not an integer"))
}
