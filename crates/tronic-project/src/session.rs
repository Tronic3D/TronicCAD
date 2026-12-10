//! An open project.

use std::path::{Path, PathBuf};
use time::OffsetDateTime;
use tronic_core::Project;
use tronic_pcb::sync::SyncReport;
use tronic_pcb::{Applied as PcbApplied, Board, FootprintDef, PcbCommand, PcbEditor, PcbError};
use tronic_schematic::{
    Applied, Connectivity, EditCommand, EditError, Editor, ElementId, Netlist, Schematic,
    SymbolDef, TextField,
};

use crate::format::{self, sha256_hex};
use crate::{store, ProjectError};

/// How a save treats changes made to the file by someone else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveMode {
    /// Fails with [`ProjectError::Conflict`] if the file changed on disk.
    IfUnchanged,
    /// Replaces the file after the user explicitly agreed. The replaced
    /// version remains available as backup.
    Overwrite,
}

/// A project being edited, bound to a file.
#[derive(Debug)]
pub struct ProjectSession {
    project: Project,
    editor: Editor,
    pcb: PcbEditor,
    path: PathBuf,
    /// Hash of the file content this session last read or wrote.
    disk_hash: String,
    dirty: bool,
    /// Counts changes, so that a snapshot is written only for new ones.
    revision: u64,
    autosaved_revision: Option<u64>,
}

impl ProjectSession {
    /// Creates a project in `location`, by default in a folder of its own
    /// named after the project. A folder made here is removed again if the
    /// project cannot be created.
    pub fn create_in(
        location: &Path,
        name: &str,
        description: &str,
        own_folder: bool,
    ) -> Result<Self, ProjectError> {
        Self::create_in_with(
            location,
            name,
            description,
            own_folder,
            Schematic::default(),
            Board::default(),
        )
    }

    /// Like [`Self::create_in`], starting from `schematic` and `board`, for
    /// example an example circuit or the outline chosen when the project was
    /// created. They are part of the first saved version, not undoable changes.
    pub fn create_in_with(
        location: &Path,
        name: &str,
        description: &str,
        own_folder: bool,
        schematic: Schematic,
        board: Board,
    ) -> Result<Self, ProjectError> {
        // The name is checked first, so that no folder is left for an invalid one.
        Project::new(name, description, OffsetDateTime::now_utc())?;
        let path = crate::location::new_project_path(location, name, own_folder)?;
        let folder = path.parent().unwrap_or(location).to_owned();
        let made = own_folder && !folder.exists();
        if own_folder {
            std::fs::create_dir_all(&folder).map_err(|source| ProjectError::Io {
                path: folder.clone(),
                source,
            })?;
        }
        Self::create_with(&path, name, description, schematic, board).inspect_err(|_| {
            if made {
                let _ = std::fs::remove_dir(&folder);
            }
        })
    }

    /// Creates a project file. Never replaces an existing file.
    pub fn create(path: &Path, name: &str, description: &str) -> Result<Self, ProjectError> {
        Self::create_with(
            path,
            name,
            description,
            Schematic::default(),
            Board::default(),
        )
    }

    fn create_with(
        path: &Path,
        name: &str,
        description: &str,
        schematic: Schematic,
        board: Board,
    ) -> Result<Self, ProjectError> {
        let path = format::with_extension(path);
        if path.exists() {
            return Err(ProjectError::AlreadyExists { path });
        }
        let project = Project::new(name, description, OffsetDateTime::now_utc())?;
        let bytes = format::encode(&project, &schematic, &board, &path)?;
        store::write_atomic(&path, &bytes)?;
        Ok(Self {
            project,
            editor: Editor::new(schematic),
            pcb: PcbEditor::new(board),
            path,
            disk_hash: sha256_hex(&bytes),
            dirty: false,
            revision: 0,
            autosaved_revision: None,
        })
    }

    /// Opens and verifies an existing project file.
    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let bytes = store::read_file(path)?;
        let document = format::decode(&bytes, path)?;
        Ok(Self {
            project: document.project,
            editor: Editor::new(document.schematic),
            pcb: PcbEditor::new(document.board),
            path: path.to_owned(),
            disk_hash: sha256_hex(&bytes),
            dirty: false,
            revision: 0,
            autosaved_revision: None,
        })
    }

    /// Opens a project file and says whether it is older than this version
    /// ([`format::upgrade_needed`]). Nothing is written yet; see
    /// [`Self::upgrade_file`].
    pub fn open_checked(path: &Path) -> Result<(Self, Option<format::Upgrade>), ProjectError> {
        let bytes = store::read_file(path)?;
        let document = format::decode(&bytes, path)?;
        let upgrade = format::upgrade_needed(&bytes, &document);
        let session = Self {
            project: document.project,
            editor: Editor::new(document.schematic),
            pcb: PcbEditor::new(document.board),
            path: path.to_owned(),
            disk_hash: sha256_hex(&bytes),
            dirty: false,
            revision: 0,
            autosaved_revision: None,
        };
        Ok((session, upgrade))
    }

    /// Saves an opened older project in the current format; the old file is
    /// kept as `.bak`. A file changed meanwhile is not overwritten. If saving
    /// fails, the project counts as unsaved, so its filled-in state is not
    /// lost silently.
    pub fn upgrade_file(&mut self) -> Result<(), ProjectError> {
        let result = self.save(SaveMode::IfUnchanged);
        if result.is_err() {
            self.mark_changed();
        }
        result
    }

    /// Continues work from a snapshot. It counts as unsaved, and the recorded
    /// file hash keeps external changes from being overwritten unnoticed.
    pub(crate) fn recovered(document: format::Document, path: PathBuf, disk_hash: String) -> Self {
        Self {
            project: document.project,
            editor: Editor::new(document.schematic),
            pcb: PcbEditor::new(document.board),
            path,
            disk_hash,
            dirty: true,
            revision: 1,
            autosaved_revision: None,
        }
    }

    pub(crate) fn disk_hash(&self) -> &str {
        &self.disk_hash
    }

    /// Whether there are unsaved changes newer than the last snapshot.
    pub fn needs_autosave(&self) -> bool {
        self.dirty && self.autosaved_revision != Some(self.revision)
    }

    pub(crate) fn mark_autosaved(&mut self) {
        self.autosaved_revision = Some(self.revision);
    }

    fn mark_changed(&mut self) {
        self.dirty = true;
        self.revision += 1;
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn schematic(&self) -> &Schematic {
        self.editor.doc()
    }

    pub fn board(&self) -> &Board {
        self.pcb.board()
    }

    pub fn pcb_can_undo(&self) -> bool {
        self.pcb.can_undo()
    }

    pub fn pcb_can_redo(&self) -> bool {
        self.pcb.can_redo()
    }

    /// The netlist of the current schematic.
    pub fn netlist(&self) -> Netlist {
        let doc = self.editor.doc();
        Netlist::build(doc, &Connectivity::analyze(doc))
    }

    /// Runs an edit command on the board.
    pub fn apply_pcb(&mut self, command: PcbCommand) -> Result<PcbApplied, PcbError> {
        let (applied, changed) = self.pcb.apply(command)?;
        if changed {
            self.mark_changed();
        }
        Ok(applied)
    }

    pub fn undo_pcb(&mut self) -> Result<(), PcbError> {
        self.pcb.undo()?;
        self.mark_changed();
        Ok(())
    }

    pub fn redo_pcb(&mut self) -> Result<(), PcbError> {
        self.pcb.redo()?;
        self.mark_changed();
        Ok(())
    }

    /// Takes over a whole board, such as an imported one, as one undo step.
    pub fn commit_board(&mut self, board: Board) {
        if self.pcb.commit(board) {
            self.mark_changed();
        }
    }

    /// Brings the board in line with the schematic.
    pub fn sync_board(
        &mut self,
        find_footprint: &dyn Fn(&str) -> Option<FootprintDef>,
    ) -> SyncReport {
        let netlist = self.netlist();
        let (report, changed) = self.pcb.sync(&netlist, find_footprint);
        if changed {
            self.mark_changed();
        }
        report
    }

    /// The part with this reference: its sheet, its id and its symbol.
    pub fn component_by_reference(
        &self,
        reference: &str,
    ) -> Option<(ElementId, ElementId, &SymbolDef)> {
        let doc = self.editor.doc();
        doc.sheets.iter().find_map(|sheet| {
            sheet
                .components
                .iter()
                .find(|component| component.reference == reference)
                .and_then(|component| {
                    let symbol = doc.symbols.get(&component.symbol)?;
                    Some((sheet.id, component.id, symbol.as_ref()))
                })
        })
    }

    /// Gives a placed part another footprint: in the schematic, where the
    /// footprint belongs, and then on the board, where the part keeps its place,
    /// rotation and side. Tracks stay; the design rule check shows what no
    /// longer fits.
    pub fn swap_footprint(
        &mut self,
        reference: &str,
        footprint: &str,
        find_footprint: &dyn Fn(&str) -> Option<FootprintDef>,
    ) -> Result<SyncReport, EditError> {
        let (sheet, id, _) = self
            .component_by_reference(reference)
            .ok_or(EditError::UnknownElement)?;
        self.apply(EditCommand::SetFootprint {
            sheet,
            id,
            footprint: Some(footprint.to_owned()),
        })?;
        Ok(self.sync_board(find_footprint))
    }

    /// Changes a placed part from the board editor: in the schematic, where
    /// the part's data lives, then on the board. A new reference is carried
    /// over to the part on the board, so that it keeps its place.
    pub fn edit_part(
        &mut self,
        reference: &str,
        edit: PartEdit,
        find_footprint: &dyn Fn(&str) -> Option<FootprintDef>,
    ) -> Result<SyncReport, PartEditError> {
        let (sheet, id, _) = self
            .component_by_reference(reference)
            .ok_or(EditError::UnknownElement)?;
        let renamed = match &edit {
            PartEdit::Component { reference: new, .. } if new.trim() != reference => {
                Some(new.trim().to_owned())
            }
            _ => None,
        };
        // A reference another part on the board has is refused before
        // anything changes.
        if let Some(new) = &renamed {
            if self
                .pcb
                .board()
                .footprints
                .iter()
                .any(|item| &item.reference == new)
            {
                return Err(PcbError::ReferenceTaken(new.clone()).into());
            }
        }
        let command = match edit {
            PartEdit::Component { reference, value } => EditCommand::SetComponent {
                sheet,
                id,
                reference,
                value,
            },
            PartEdit::Footprint { footprint } => EditCommand::SetFootprint {
                sheet,
                id,
                footprint,
            },
            PartEdit::Datasheet { datasheet } => EditCommand::SetDatasheet {
                sheet,
                id,
                datasheet,
            },
            PartEdit::ResetText { field } => EditCommand::MoveText {
                sheet,
                id,
                field,
                offset: None,
            },
        };
        self.apply(command)?;
        if let Some(new) = renamed {
            if self
                .pcb
                .board()
                .footprints
                .iter()
                .any(|item| item.reference == reference)
            {
                self.apply_pcb(PcbCommand::RenamePart {
                    from: reference.to_owned(),
                    to: new,
                })?;
            }
        }
        Ok(self.sync_board(find_footprint))
    }

    pub fn can_undo(&self) -> bool {
        self.editor.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.editor.can_redo()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Updates project metadata in memory. On error nothing changes.
    pub fn update_metadata(&mut self, name: &str, description: &str) -> Result<(), ProjectError> {
        if self.project.set_metadata(name, description)? {
            self.mark_changed();
        }
        Ok(())
    }

    /// Runs an edit command on the schematic.
    pub fn apply(&mut self, command: EditCommand) -> Result<Applied, EditError> {
        let revision_before = self.editor.doc().clone();
        let applied = self.editor.apply(command)?;
        if *self.editor.doc() != revision_before {
            self.mark_changed();
        }
        Ok(applied)
    }

    /// Takes over a reviewed set of changes as one undo step.
    pub fn commit_schematic(&mut self, doc: Schematic) {
        self.editor.commit(doc);
        self.mark_changed();
    }

    pub fn undo(&mut self) -> Result<(), EditError> {
        self.editor.undo()?;
        self.mark_changed();
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), EditError> {
        self.editor.redo()?;
        self.mark_changed();
        Ok(())
    }

    /// Embeds symbols in the project, which keeps it readable on its own.
    pub fn add_symbols(&mut self, symbols: impl IntoIterator<Item = SymbolDef>) {
        self.editor.add_symbols(symbols);
        self.mark_changed();
    }

    /// Writes the project to its file.
    pub fn save(&mut self, mode: SaveMode) -> Result<(), ProjectError> {
        if mode == SaveMode::IfUnchanged {
            // A deleted file is no conflict: writing it loses nothing.
            if let Some(current) = store::read_if_exists(&self.path)? {
                if sha256_hex(&current) != self.disk_hash {
                    return Err(ProjectError::Conflict {
                        path: self.path.clone(),
                    });
                }
            }
        }
        let path = self.path.clone();
        self.write_to(&path)
    }

    /// Writes the project to a new file and continues working on that file.
    /// Callers confirm replacing an existing target beforehand.
    pub fn save_as(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.write_to(&format::with_extension(path))
    }

    fn write_to(&mut self, path: &Path) -> Result<(), ProjectError> {
        let mut updated = self.project.clone();
        updated.modified_at = OffsetDateTime::now_utc();
        let bytes = format::encode(&updated, self.editor.doc(), self.pcb.board(), path)?;
        store::write_atomic(path, &bytes)?;
        // State changes only after the file is safely written.
        self.project = updated;
        self.path = path.to_owned();
        self.disk_hash = sha256_hex(&bytes);
        self.dirty = false;
        Ok(())
    }
}

/// A change to a placed part made in the board editor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PartEdit {
    Component {
        reference: String,
        value: String,
    },
    Footprint {
        footprint: Option<String>,
    },
    Datasheet {
        datasheet: Option<String>,
    },
    /// Puts the reference or value text back to its place in the schematic.
    ResetText {
        field: TextField,
    },
}

/// Why a part could not be changed from the board editor.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PartEditError {
    #[error(transparent)]
    Schematic(#[from] EditError),
    #[error(transparent)]
    Board(#[from] PcbError),
}
