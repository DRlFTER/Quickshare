use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::hdl::info::{TransferMetadata, WifiPause};
use crate::hdl::State;

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, TS)]
#[ts(export)]
pub enum ChannelDirection {
    #[default]
    FrontToLib,
    LibToFront,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[ts(export)]
pub enum ChannelAction {
    AcceptTransfer,
    /// Accept, and pause this PC's Wi-Fi so the direct link runs faster
    /// (only when the metadata carries a `wifi_pause` offer)
    AcceptTransferFast,
    RejectTransfer,
    CancelTransfer,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, TS)]
#[ts(export)]
pub enum TransferType {
    Inbound,
    Outbound,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ChannelMessage {
    pub id: String,
    pub direction: ChannelDirection,

    // Only present when channelDirection is frontToLib
    pub action: Option<ChannelAction>,

    // Only present when channelDirection is libToFront
    pub rtype: Option<TransferType>,
    pub state: Option<State>,
    pub meta: Option<TransferMetadata>,
}
