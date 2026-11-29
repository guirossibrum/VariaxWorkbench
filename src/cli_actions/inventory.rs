//! Action names come from the same typed vocabulary the GUI passes to the
//! session log. Each match is exhaustive, including parameterized variants.
//! Fields identify the target or value within the mapped action.

use crate::{
    device_probe::Stage as DeviceCheckStage,
    rig_check::diagnostics::{
        Choice as RigCheckChoice, Control as RigCheckControl, Prompt as RigCheckPrompt,
    },
    session_log::{
        Command as VariaxCommand, Control, Decision as VariaxDecision, DeviceCheckAuxAction,
        DeviceCheckIntent, Dialog as VariaxDialog, EditorAction, Hd500xChoices, Hd500xDefaultGroup,
        Hd500xEdit, Hd500xField, Hd500xFileCommand, Hd500xIntent, Hd500xParameter,
        HelpLink as VariaxHelpLink, Inspector as VariaxInspector,
        NumericGesture as VariaxNumericGesture, PodxtAction, PodxtDropDirection, PodxtEditScope,
        PodxtFileControl, PodxtSelection, PodxtStageBlock, RecordingAction, RecordingFormat,
        SharedWidget, ShellAction, TextField as VariaxTextField, Transfer as VariaxTransfer,
        TransferBuffer as VariaxTransferBuffer, UiAction,
    },
};

use super::{Coverage, LegacyCommand as L, Split, WorkbenchCommand as W, legacy, workbench};

macro_rules! gui_inventory {
    ($($ty:ident { $($coverage:expr => [$($variant:ident,)+];)+ })+) => {
        $(
            const _: fn($ty) -> Coverage = |action| match action {
                $($($ty::$variant { .. } => $coverage,)+)+
            };
        )+
        pub(super) const GROUPS: &[&[(&str, Coverage)]] = &[
            DESKTOP_METADATA,
            $(&[
                $($( (concat!(stringify!($ty), "::", stringify!($variant)), $coverage), )+)+
            ],)+
        ];
    };
}

// Launcher actions without a session-log control ID.
const DESKTOP_METADATA: &[(&str, Coverage)] = &[
    ("Desktop launcher help", workbench(W::Help)),
    (
        "Desktop launcher compiled log default",
        workbench(W::LogDefaultLevel),
    ),
    ("Desktop launcher version and build", Split::Shell.pending()),
    ("Desktop screenshot output", Split::Shell.pending()),
];

gui_inventory! {
    Control {
      Split::OfflineFile.pending() => [
        HdOpenFile,
        HdEffectEnabled,
        HdEffectSlot,
        Hd500xEditor,
        PodxtFileControl,
        PodxtCommand,
        SharedWidget,
        VariaxEditor,
      ];
      Split::Recall.pending() => [
        PodxtChannel,
      ];
      Split::LiveEdits.pending() => [
        PodxtControl,
      ];
      Split::Shell.pending() => [
        ShellCommand,
        Recording,
      ];
      Split::DeviceReads.pending() => [
        DeviceCheck,
      ];
    }
    UiAction {
      Split::Shell.pending() => [
        Button,
        Recording,
        ShellCommand,
        ShellCloseTab,
      ];
      Split::OfflineFile.pending() => [
        Hd500xEditor,
        SharedWidget,
        VariaxEditor,
        Switch,
        Dial,
        Choice,
        PodxtCommand,
        PodxtSelection,
        PodxtDrop,
      ];
      Split::DeviceReads.pending() => [
        DeviceCheck,
      ];
      Split::LiveEdits.pending() => [
        PodxtEdit,
      ];
    }
    ShellAction {
      Split::OfflineFile.pending() => [
        OpenInEditor,
        OpenFile,
        Save,
        SaveAs,
        SaveCopy,
        Undo,
        Redo,
        NewOfflineTab,
        EditOffline,
        OpenOfflineEditor,
      ];
      Split::Shell.pending() => [
        Quit,
        Home,
        SelectTab,
        CloseTab,
        CancelClose,
        CloseAffectedTab,
        DiscardClose,
        SaveClose,
        OfflineMenu,
        ToolsMenu,
        OpenRecording,
        Diagnostics,
        OpenLogFolder,
        ExportSessionLog,
      ];
      Split::DeviceReads.pending() => [
        OpenDeviceCheck,
        DetectDevices,
        ConfirmDetection,
        RetryGuitar,
        ConfirmGuitarRecovery,
        CancelEditorRead,
        OpenConnectedEditor,
        OpenConnectedEditors,
        AllowDownload,
        SkipDownload,
        CancelDownload,
        RetryDownload,
        ShowSyncProgress,
        HideSyncProgress,
        CloseSyncProgress,
      ];
      workbench(W::Help) => [
        Help,
      ];
    }
    DeviceCheckIntent {
      Split::DeviceReads.pending() => [
        Consent,
        Close,
        Restart,
      ];
      Split::Shell.pending() => [
        CopyReport,
        SaveReport,
      ];
    }
    DeviceCheckAuxAction {
      Split::DeviceReads.pending() => [
        VariaxBackup,
        VariaxFullBackup,
        PodxtBackup,
      ];
      Split::LiveEdits.pending() => [
        TryCurrentTone,
      ];
      Split::Recall.pending() => [
        PlaySavedTone,
      ];
    }
    DeviceCheckStage {
      Split::DeviceReads.pending() => [
        UsbRecognition,
        Identification,
        SettingsRead,
        ChangeCheck,
      ];
    }
    PodxtAction {
      Split::OfflineFile.pending() => [
        FileActions,
        OpenFileEditor,
        OpenToneFile,
        ImportLibraryBackup,
        NewTone,
        NewBundle,
        NewCollection,
        PracticeAmpAndEffects,
        PracticeStompboxCollection,
        ExportFileToneList,
        SaveCopy,
        RevertFileEdits,
        ConfirmFileRevert,
        CancelFileRevert,
        CaptureSwapBuffer,
        SwapToneSettings,
        UndoFileEdit,
        RedoFileEdit,
        SaveCopyAndOpen,
        DiscardAndOpen,
        CancelOpen,
        ApplyName,
        ApplyMetadata,
        KeepEditingOnClose,
        DiscardLockerChangesOnClose,
        DiscardDraftsOnClose,
        DiscardTextDraft,
        SaveToneAndClose,
        DiscardToneOnClose,
        SaveBankAndClose,
        DiscardBankOnClose,
        EditPlayingCopy,
        BackToPlayingTone,
        ViewChannelCopy,
        OpenChannelCopy,
        SelectFileBank,
        SelectFileTone,
        ManageEntry,
        DuplicateEntry,
        RemoveEntry,
        MoveEntryUp,
        MoveEntryDown,
        SelectStageBlock,
        ResetEq,
        OpenToneLocker,
        CloseToneLocker,
        ChooseFileFolder,
        SelectLockerFile,
        OpenLockerFile,
        CopyLockerFileTone,
        SaveLockerClipboard,
        SelectBackupSlot,
        OpenBackupCopy,
        ExportDeviceList,
        SaveDroppedDeviceCopy,
        DropLockerTone,
      ];
      Split::LiveEdits.pending() => [
        DiscardStagedEditsOnClose,
        ApplyPendingAmpOnClose,
        DiscardPendingAmpOnClose,
        ApplyPendingEqResetOnClose,
        DiscardPendingEqResetOnClose,
        TapTempo,
        EnterEdit,
        EnterLive,
        ViewStagedTone,
        ApplyStagedEdits,
        UndoLiveEdits,
        CancelLiveUndo,
        DiscardStagedEdits,
        EndEditSession,
        RecoverEditSession,
        ReplaySessionDraft,
        ResendWholeTone,
      ];
      Split::Shell.pending() => [
        OpenModelPacks,
      ];
      Split::DeviceReads.pending() => [
        ReadPlayingTone,
        OpenTuner,
        StopTuner,
        DismissTuner,
        ReadLibrary,
        CancelLibraryRead,
        SaveDeviceBackup,
        CancelDiagnosticRead,
        FollowPlayingTone,
        ReadDiagnosticGlobals,
        ReadDiagnosticPacks,
        ReadDiagnosticTone,
        ReadStartupTone,
        RefreshToneBank,
        RetryEditorLock,
      ];
      Split::Recall.pending() => [
        ConfirmChannelSwitch,
        CancelChannelSwitch,
        ReviewLockerChannel,
        DismissLockerChannelReview,
      ];
      Split::Stores.pending() => [
        ReviewCurrentStore,
        CloseCurrentStore,
        VerifyCurrentStoreBackup,
        StoreCurrentTone,
        StoreSyncSlot,
        CancelStore,
        StageDeviceBundle,
        SelectDeviceSlot,
        OpenDeviceCopy,
        CopyDeviceTone,
        StageClipboardTone,
        StageEditorTone,
        StageSlotRename,
        QueueSync,
        QueueSelectedSlot,
        RevertSelectedSlot,
        RevertStagedSlots,
        ChooseSyncBackup,
        PrepareSyncSlot,
        CancelSync,
        StageDroppedLockerTone,
        SelectStoreBank,
        SelectStoreSlot,
        StoreOriginalSlot,
        VerifyOriginalStoreBackup,
        VerifyWholeToneBackup,
      ];
    }
    PodxtFileControl {
      Split::OfflineFile.pending() => [
        VolumePedalLevel,
        DelayCrossover,
        DiToModel,
        DiDelay,
        VariaxFamily,
        VariaxFamily0Model,
        VariaxFamily0Param1,
        VariaxFamily1Model,
        VariaxFamily1Param1,
        VariaxFamily1Param2,
        VariaxFamily2Model,
        VariaxFamily2Param1,
        VariaxFamily2Param2,
        VariaxFamily2Param3,
        VariaxFamily3Model,
        VariaxFamily3Param1,
        VariaxFamily4Model,
        VariaxFamily4Param1,
        LoadAmpDefaults,
        MetalShop,
        CollectorClassics,
        FxJunkie,
        BassExpansion,
      ];
    }
    PodxtEditScope {
      Split::OfflineFile.pending() => [
        File,
      ];
      Split::LiveEdits.pending() => [
        Staged,
      ];
    }
    PodxtSelection {
      Split::OfflineFile.pending() => [
        StageBlock,
        BackupSlot,
        FileBank,
        FileTone,
        LockerFile,
      ];
      Split::Stores.pending() => [
        StoreBank,
        StoreSlot,
        DeviceSlot,
      ];
    }
    PodxtDropDirection {
      Split::OfflineFile.pending() => [
        DeviceToFiles,
        FileToFiles,
        FileOutside,
        DeviceOutside,
      ];
      Split::Stores.pending() => [
        FileToDevice,
        DeviceToDevice,
      ];
    }
    PodxtStageBlock {
      Split::OfflineFile.pending() => [
        Gate,
        Wah,
        Stomp,
        Amp,
        Comp,
        Eq,
        Vol,
        Mod,
        Delay,
        Reverb,
      ];
    }
    Hd500xIntent {
      Split::OfflineFile.pending() => [
        File,
        ExtractPreset,
        Edit,
        KeepEditing,
        DiscardUnsaved,
      ];
    }
    Hd500xFileCommand {
      Split::OfflineFile.pending() => [
        Open,
        SaveCopy,
        SaveAndClose,
      ];
    }
    Hd500xEdit {
      Split::OfflineFile.pending() => [
        Select,
        Adjust,
        ToggleMenu,
        Stage,
        Apply,
        Discard,
        KeepEditing,
      ];
    }
    Hd500xField {
      Split::OfflineFile.pending() => [
        LibraryEntry,
        EffectEnabled,
        EffectSlot,
        SetlistIndex,
        PresetIndex,
        ReverbDefaultsPanel,
        DefaultModel,
        Type1Selector,
        MappedSelector,
        NumericSelector,
        Parameter,
        Choice,
      ];
    }
    Hd500xDefaultGroup {
      Split::OfflineFile.pending() => [
        Fixed,
        Distortion,
        Dynamics,
        Reverb,
      ];
    }
    Hd500xParameter {
      Split::OfflineFile.pending() => [
        Type1,
        Mapped,
        Numeric,
      ];
    }
    Hd500xChoices {
      Split::OfflineFile.pending() => [
        Type8,
        Type9,
        Type10,
        Type11,
        Type12,
        Type13,
        Type19,
      ];
    }
    EditorAction {
      Split::OfflineFile.pending() => [
        Command,
        PickerAdmission,
        PickerResult,
        CommandResult,
        TuningShift,
        Decision,
        AutoSelectControls,
        Inspector,
        FrontPickup,
        Model,
        ModelEnabled,
        ParameterSwitch,
        ParameterInteger,
        ParameterNumber,
        SlotCommand,
        Transfer,
        Selection,
        PickupPosition,
        TuningSelection,
        TuningShifts,
        ResetDetune,
        TextEdited,
      ];
      Split::LiveEdits.pending() => [
        LiveDispatch,
        LiveEditing,
      ];
      Split::Recall.pending() => [
        SavedRecallLocal,
      ];
      Split::Shell.pending() => [
        HelpLink,
      ];
      Split::DeviceReads.pending() => [
        Follow,
      ];
      Split::Stores.pending() => [
        StringPreview,
        StringLevel,
      ];
    }
    VariaxCommand {
      Split::Shell.pending() => [
        Preferences,
        OpenArtworkFolder,
        OpenBodyDefinitions,
        OpenFactoryArchive,
        FactoryReference,
        RefreshRepository,
        CopyFollowError,
      ];
      Split::OfflineFile.pending() => [
        OpenLibraryBackup,
        ConvertLibraryBackup,
        OpenFile,
        OpenDownloadedLibrary,
        Save,
        SaveAs,
        RevertSlot,
        Undo,
        Redo,
        RenameSlot,
        CopySlot,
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
        OpenNewFileMenu,
        OpenModelMenu,
        OpenLibraryMenu,
        OpenSlotMenu,
        RenameBank,
        ManageTuningPresets,
        ResetTwelveString,
        PickupPositions,
      ];
      legacy(L::ExtractPreset) => [
        SaveSlot,
      ];
      legacy(L::ReplacePreset) => [
        ReplaceSlot,
      ];
      Split::Stores.pending() => [
        WriteToDevice,
        StringVolume,
        Sync,
      ];
      Split::DeviceReads.pending() => [
        ReadUnmodified,
        OpenGuitarMenu,
        GetEditBuffer,
        Download,
      ];
      Split::LiveEdits.pending() => [
        LiveEditUpdate,
        SendEditBuffer,
      ];
      Split::Recall.pending() => [
        RecallDeviceModel,
      ];
    }
    VariaxDialog {
      Split::OfflineFile.pending() => [
        UnsavedChanges,
        BankRename,
        NewModelCollision,
        SlotReplacement,
        SlotTransfer,
        PickupPositions,
        TuningPresets,
      ];
      Split::Shell.pending() => [
        Preferences,
        FactoryReference,
      ];
      Split::DeviceReads.pending() => [
        Download,
      ];
      Split::Stores.pending() => [
        Sync,
        StringVolume,
      ];
    }
    VariaxDecision {
      Split::OfflineFile.pending() => [
        Save,
        SaveAs,
        Discard,
        Cancel,
        Confirm,
        KeepDocument,
        ReplaceDocument,
        Retry,
        Acknowledge,
        Add,
        Delete,
        Load,
      ];
      Split::DeviceReads.pending() => [
        ReadUnmodified,
      ];
      Split::Stores.pending() => [
        Write,
      ];
    }
    VariaxTextField {
      Split::OfflineFile.pending() => [
        ModelName,
        Author,
        Notes,
        BankName,
        TuningName,
      ];
      Split::Shell.pending() => [
        DefaultAuthor,
      ];
    }
    VariaxInspector {
      Split::OfflineFile.pending() => [
        Body,
        Pickups,
        Controls,
      ];
    }
    VariaxNumericGesture {
      Split::OfflineFile.pending() => [
        Dial,
        Choice,
        Slider,
        Reset,
      ];
    }
    VariaxTransfer {
      Split::OfflineFile.pending() => [
        Copy,
        Paste,
        Swap,
      ];
    }
    VariaxTransferBuffer {
      Split::OfflineFile.pending() => [
        ModelClipboard,
        ModelSwap,
        BankClipboard,
        BankSwap,
      ];
    }
    VariaxHelpLink {
      Split::Shell.pending() => [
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
      ];
    }
    SharedWidget {
      Split::OfflineFile.pending() => [
        TuningEnable,
        TuningPresets,
        TuningMixLock,
        TuningReset,
        TuningFlatten,
        TuningSharpen,
        TuningShiftField,
        TuningShiftLane,
        TuningMix,
        TuningDetune,
        BodySelect,
        PickupSelect,
        PickupEnable,
        PickupPosition,
        PickupAngle,
      ];
      Split::DeviceReads.pending() => [
        TunerView,
      ];
    }
    RecordingAction {
      Split::Shell.pending() => [
        SelectRoute,
        SelectClock,
        SelectInput,
        InspectPodxt,
        CheckExternal,
        LoadWav,
        Start,
        Feed,
        Stop,
        Cancel,
        Save,
        Close,
        QuitKeep,
        QuitDiscard,
      ];
    }
    RecordingFormat {
      Split::Shell.pending() => [
        Wav,
        Aiff,
      ];
    }
    RigCheckControl {
      workbench(W::RigCheckPractice) => [
        StartNew,
        Mode,
        ReviewResult,
        ReturnToCurrentStep,
        RunSkippedCheck,
        OpenSkippedCheck,
        ReportDifference,
      ];
      workbench(W::RigCheckReportLast) => [
        OpenLastReport,
      ];
      workbench(W::RigCheckReportShow) => [
        ChooseReport,
        BrowseLegacyReports,
        PreviewReport,
      ];
      workbench(W::RigCheckReportCopy) => [
        SaveReport,
      ];
      Split::RigCheckReal.pending() => [
        ResumeReport,
        OpenSourceReport,
        StartFresh,
      ];
    }
    RigCheckPrompt {
      workbench(W::RigCheckPractice) => [
        Start,
        Stage,
        Result,
        Evidence,
        Save,
        GuidedReady,
        GuidedAdvance,
        GuidedRetry,
        CableConnected,
        Listen,
        History,
        RecoverSkipped,
        Stop,
        ListeningNote,
      ];
      workbench(W::RigCheckReportCopy) => [
        ReportCopy,
      ];
      Split::RigCheckReal.pending() => [
        Resume,
        BeforeRun,
      ];
    }
    RigCheckChoice {
      workbench(W::RigCheckPractice) => [
        Accept,
        Decline,
        Run,
        Skip,
        Stop,
        Continue,
        Repeat,
        Different,
        Yes,
        No,
        NotSure,
        Back,
        Mismatch,
        Extend,
      ];
    }
}
