//! Typed editor facts; user-entered text and device identifiers are excluded.

use serde::Serialize;

use crate::session_log::WidgetInput;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Preferences,
    OpenArtworkFolder,
    OpenBodyDefinitions,
    OpenFactoryArchive,
    OpenLibraryBackup,
    CloseLibrarian,
    BrowseLibraryDirectory,
    OpenLibraryBrowser,
    DetachLibraryBrowser,
    CloseLibraryBrowser,
    EditLibraryModel,
    PreviewLibraryModel,
    AuditionLibraryModel,
    RenameLibraryRow,
    DropLibraryRows,
    SaveLibraryBrowser,
    SaveLibraryBrowserAs,
    NewLibraryBrowser,
    DeleteLibraryFile,
    RenameLibraryFile,
    SelectLibrarianModel,
    ConvertLibraryBackup,
    OpenFile,
    OpenDownloadedLibrary,
    Save,
    SaveAs,
    SaveSlot,
    SelectModelForExport,
    SaveSelectedModels,
    OpenCollectionMenu,
    SelectCollectionFolder,
    AddCollectionFolder,
    DeleteCollectionItem,
    MoveCollectionItem,
    ConvertLibrary,
    OpenLibraryTransferMenu,
    ReplaceSlot,
    RevertSlot,
    Undo,
    Redo,
    RevertToOriginal,
    RenameSlot,
    CopySlot,
    OpenCurrentPatchMenu,
    CopyCurrentPatch,
    PasteCurrentPatch,
    CopyCurrentPatchToSwap,
    PasteCurrentPatchFromSwap,
    SwapCurrentPatch,
    PasteSlot,
    EditSlot,
    LoadSlot,
    NewModel,
    NewLibrary,
    NewCollection,
    AddDefaultModel,
    ExportHtml,
    ReturnToLibrary,
    PlaceModel,
    WriteToDevice,
    ReadUnmodified,
    OpenNewFileMenu,
    OpenGuitarMenu,
    OpenModelMenu,
    OpenLibraryMenu,
    OpenSlotMenu,
    RenameBank,
    FactoryReference,
    RefreshRepository,
    ManageTuningPresets,
    ResetTwelveString,
    PickupPositions,
    StringVolume,
    Sync,
    SelectSyncRow,
    LiveEditUpdate,
    RecallDeviceModel,
    SelectDevicePreset,
    SendEditBuffer,
    GetEditBuffer,
    Download,
    SaveBackupBundle,
    OpenTaperChoices,
    OpenModelChoices,
    OpenElectricalChoices,
    OpenBankChoices,
    OpenPlacementChoices,
    OpenPickupPositionChoices,
    OpenFollowError,
    CopyFollowError,
}

impl From<crate::HistoryAction> for Command {
    fn from(action: crate::HistoryAction) -> Self {
        match action {
            crate::HistoryAction::Undo => Self::Undo,
            crate::HistoryAction::Redo => Self::Redo,
            crate::HistoryAction::RevertToOriginal => Self::RevertToOriginal,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialog {
    UnsavedChanges,
    MatchFilename,
    Preferences,
    BankRename,
    NewModelCollision,
    SlotReplacement,
    SlotTransfer,
    LibraryTransfer,
    CollectionEdit,
    LibraryClose,
    PickupPositions,
    DspOverload,
    TuningPresets,
    FactoryReference,
    Download,
    Sync,
    StringVolume,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    MatchFilename,
    KeepFilename,
    Save,
    SaveAs,
    Discard,
    Cancel,
    Confirm,
    KeepDocument,
    ReplaceDocument,
    Retry,
    ReadUnmodified,
    Write,
    Acknowledge,
    Add,
    Delete,
    Load,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextField {
    ModelName,
    Author,
    Notes,
    DefaultAuthor,
    BankName,
    TuningName,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Inspector {
    Body,
    Pickups,
    Controls,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Position {
    pub bank: usize,
    pub slot: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NumericGesture {
    Dial,
    Choice,
    Slider,
    Reset,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveStage {
    Admission,
    Queue,
    Coalesce,
    Supersede,
    HoldOff,
    Dispatch,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveSubmitEvent {
    NoVerifiedAttachment,
    AdapterUnavailable,
    GateClosed,
    NoPlayableModel,
    HistoricalLibrary,
    PhysicalSelectionPending,
    MissingPreferences,
    BackupRequired,
    CoefficientProfile,
    PreparationFailed,
    NoHolder,
    HolderNotReady,
    HolderBusy,
    HolderEnded,
    Cancelled,
    Submitted,
    Executing,
    ExchangeFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecallFallback {
    StaleProof,
    ListenerGap,
    MissingProgramImage,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PickerStage {
    Selection,
    BackupSource,
    BackupDestination,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transfer {
    Copy,
    Paste,
    Swap,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryTransferDirection {
    Get,
    Send,
}

impl From<crate::document::LibraryTransfer> for LibraryTransferDirection {
    fn from(direction: crate::document::LibraryTransfer) -> Self {
        match direction {
            crate::document::LibraryTransfer::Get => Self::Get,
            crate::document::LibraryTransfer::Send => Self::Send,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferBuffer {
    ModelClipboard,
    ModelSwap,
    BankClipboard,
    BankSwap,
}

impl From<crate::document::SlotBuffer> for TransferBuffer {
    fn from(buffer: crate::document::SlotBuffer) -> Self {
        use crate::document::SlotBuffer;
        match buffer {
            SlotBuffer::ModelClipboard => Self::ModelClipboard,
            SlotBuffer::ModelSwap => Self::ModelSwap,
            SlotBuffer::BankClipboard => Self::BankClipboard,
            SlotBuffer::BankSwap => Self::BankSwap,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpLink {
    G1Procedure,
    G1Test,
    PhaseTwoReview,
    PhaseThreeReview,
    CompletePresets,
    CustomTunings,
    OfflineResults,
    CalculationReference,
    ProjectBoard,
    Issues,
    PullRequests,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "id", rename_all = "snake_case")]
pub enum EditorAction {
    OfflineEdit,
    OfflineInspect,
    Command {
        command: Command,
        input: WidgetInput,
    },
    PickerAdmission {
        command: Command,
        stage: PickerStage,
    },
    PickerResult {
        command: Command,
        stage: PickerStage,
    },
    CommandResult {
        command: Command,
    },
    LibrarianAudition {
        restore: bool,
    },
    LiveDispatch {
        command: Command,
        stage: LiveStage,
    },
    SavedRecallLocal {
        reason: RecallFallback,
    },
    TuningShift {
        string: usize,
        old: Option<i32>,
        new: i32,
        release: bool,
    },
    HelpLink {
        link: HelpLink,
        input: WidgetInput,
    },
    Decision {
        dialog: Dialog,
        decision: Decision,
        input: WidgetInput,
    },
    SyncRow {
        command: Command,
        bank: usize,
        slot: Option<usize>,
        selected: bool,
        input: WidgetInput,
    },
    Follow {
        old: bool,
        new: bool,
        input: WidgetInput,
    },
    RenderedSend {
        math_profile: &'static str,
    },
    LiveSubmit {
        event: LiveSubmitEvent,
    },
    AutoSelectControls {
        old: bool,
        new: bool,
        input: WidgetInput,
    },
    Inspector {
        old: Inspector,
        new: Inspector,
        input: WidgetInput,
    },
    FrontPickup {
        old: u32,
        new: u32,
        input: WidgetInput,
    },
    Model {
        slot: u32,
        old: u32,
        new: u32,
        input: WidgetInput,
    },
    ModelEnabled {
        slot: u32,
        old: bool,
        new: bool,
        input: WidgetInput,
    },
    ParameterSwitch {
        slot: u32,
        parameter: u32,
        old: bool,
        new: bool,
        input: WidgetInput,
    },
    ParameterInteger {
        slot: u32,
        parameter: u32,
        old: i32,
        new: i32,
        input: WidgetInput,
    },
    ParameterNumber {
        slot: u32,
        parameter: u32,
        old: Option<f32>,
        new: f32,
        gesture: NumericGesture,
        input: WidgetInput,
    },
    SlotCommand {
        command: Command,
        previous: Option<Position>,
        position: Position,
        input: WidgetInput,
    },
    LibraryTransfer {
        direction: LibraryTransferDirection,
        bank: usize,
        slot: Option<usize>,
        input: WidgetInput,
    },
    Transfer {
        action: Transfer,
        buffer: TransferBuffer,
        input: WidgetInput,
    },
    Selection {
        old: Option<Position>,
        new: Position,
        input: WidgetInput,
    },
    PickupPosition {
        slot: u32,
        old: usize,
        new: usize,
        input: WidgetInput,
    },
    TuningSelection {
        old: Option<usize>,
        new: usize,
        input: WidgetInput,
    },
    TuningShifts {
        old: [i32; 6],
        new: [i32; 6],
        old_enabled: bool,
        new_enabled: bool,
        input: WidgetInput,
    },
    ResetDetune {
        old: [Option<f32>; 6],
        new: [f32; 6],
        input: WidgetInput,
    },
    StringPreview,
    StringLevel {
        string: u8,
        old: f64,
        new: f64,
        input: WidgetInput,
    },
    TextEdited {
        field: TextField,
        input: WidgetInput,
    },
}

impl From<(usize, usize)> for Position {
    fn from((bank, slot): (usize, usize)) -> Self {
        Self { bank, slot }
    }
}
