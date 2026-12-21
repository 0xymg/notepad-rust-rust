use super::*;
use rspad::recovery::portable::read_manifest;

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace=rspad,no_json)]
pub(in crate::editor) enum Transfer {
    Import,
    Validate,
    Export,
}

impl Pad {
    pub(super) fn check_plan(&self, next: &Bindings, cx: &App) -> Result<Vec<KeyBinding>, String> {
        let mut mapper = self.shortcuts.additional();
        mapper.set_commands(&next.commands);
        let bindings = mapper
            .plan(&next.shortcuts, cx)
            .map_err(|id| format!("Shortcut conflict · {id}"))?;
        for saved in &next.macros {
            if let Some(key) = &saved.shortcut {
                let stroke = Keystroke::parse_with_os(key, cx.platform_info().os)
                    .map_err(|_| format!("Invalid shortcut · {key}"))?;
                if conflicts(&bindings, &stroke) {
                    return Err(format!("Macro shortcut conflict · {} · {key}", saved.name));
                }
            }
        }
        Ok(bindings)
    }

    pub(in crate::editor) fn transfer_keys(
        &mut self,
        mode: Transfer,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.library.busy || self.tape.recording() || self.recovery.store.is_none() {
            self.status = "Wait for settings to load and stop macro recording first".into();
            cx.notify();
            return;
        }
        let before = self.binding_snapshot();
        let folder = self
            .tabs
            .get(self.active)
            .map(Tab::output_folder)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default()
            });
        let open = (mode != Transfer::Export).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Choose shortcuts.xml".into()),
            })
        });
        cx.spawn_in(w,async move |view,cx|{
            let plan=if let Some(open)=open{
                let Ok(Ok(Some(files)))=open.await else{return};
                let Some(path)=files.into_iter().next() else{return};
                let data=cx.background_spawn(async move{read_manifest(&path)}).await;
                view.update(cx,|pad,cx|{
                    let (next,mut notes)=xml::review(&data?,&before,pad.shortcuts.entries())?;
                    pad.check_plan(&next,cx)?;
                    if notes.is_empty(){notes.push("No changes".into())}
                    notes.insert(0,"Ctrl maps to Command. Run entries open for review. No command will run during import.".into());
                    Ok::<_,String>((next,notes,None))
                })
            }else{
                view.update(cx,|pad,_|{
                    let (xml,notes)=xml::export(&before,pad.shortcuts.entries())?;
                    Ok((before.clone(),notes,Some(xml)))
                })
            };
            let Ok(result)=plan else{return};
            let (next,notes,xml)=match result{
                Ok(plan)=>plan,
                Err(error)=>{
                    let _=view.update_in(cx,|p,w,cx|{
                        p.status=error.clone();
                        drop(w.prompt(PromptLevel::Warning,"Cannot use shortcuts.xml",Some(&error),&["OK"],cx));
                        cx.notify();
                    });
                    return;
                }
            };
            let apply=mode==Transfer::Import && before!=next;
            let title=match mode{Transfer::Validate=>"Validate shortcuts.xml",Transfer::Import=>"Review shortcuts.xml",Transfer::Export=>"Export shortcuts.xml"};
            let details=notes.join("\n").chars().collect::<Vec<_>>();
            let pages=details.chunks(700);
            let total=pages.len();
            for (i,page) in pages.enumerate(){
                let detail=page.iter().collect::<String>();
                let button=if i+1<total{"Next"}else if apply{"Import"}else if xml.is_some(){"Choose File…"}else{"Done"};
                let Ok(prompt)=view.update_in(cx,|_,w,cx|w.prompt(PromptLevel::Info,&format!("{title} · {} / {total}",i+1),Some(&detail),&["Cancel",button],cx)) else{return};
                if !matches!(prompt.await,Ok(1)){return}
            }
            if let Some(xml)=xml{
                let Ok(save)=view.update(cx,|_,cx|cx.prompt_for_new_path(&folder,Some("shortcuts.xml"))) else{return};
                let Ok(Ok(Some(path)))=save.await else{return};
                let result=cx.background_spawn(async move{rspad::document::write_new_export(&path,xml.as_bytes())}).await;
                let _=view.update(cx,|pad,cx|{
                    pad.status=result.map(|_|"Exported shortcuts.xml".to_owned()).unwrap_or_else(|e|format!("Export failed · {e}"));
                    cx.notify();
                });
            }else if apply{
                let _=view.update(cx,|pad,cx|{
                    pad.status=pad.commit_bindings(&before,&next,None,cx).map(|_|"Imported shortcuts.xml".to_owned()).unwrap_or_else(|e|format!("Import failed · {e}"));
                    cx.notify();
                });
            }
        }).detach();
    }
}
