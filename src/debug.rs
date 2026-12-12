//! Interactive frame debugger and tracer (Phase 8), written from
//! scratch on the interpreter's per-frame debug hook
//! (`run_with_debug_hook`).
//!
//! `pmd debug <file>` pauses before the first main frame and reads
//! commands from stdin, one per line, so sessions are scriptable
//! (`printf 'break fn fact\ncontinue\nslots\nquit\n' | pmd debug
//! prog.pds`). `pmd trace <file>` prints every frame as it executes
//! and never pauses. Program output is flushed as it is produced.
//!
//! Commands:
//!
//! ```text
//! help                  this list
//! break <frame>         breakpoint at a frame index
//! break fn <name>       breakpoint at a function's first frame
//! break main            breakpoint at main's first frame
//! breakpoints           list breakpoints
//! delete <frame|name>   remove a breakpoint (clear = all)
//! step | s              execute one frame (into calls)
//! next | n              execute until the next frame at this depth
//! finish                run until the current function returns
//! continue | c          run to the next breakpoint
//! slots | vars          computed SSA slots of the current segment
//! print %<frame>        one slot's value (also: p <frame>)
//! globals               module globals/constants and their values
//! where | bt            call stack (segment names)
//! frame                 current frame details
//! trace on|off          print frames while running
//! quit | q              abort the program and exit the debugger
//! ```
//!
//! An empty line repeats the last step/next/continue. End of stdin
//! means "continue to completion" (no more pauses), which makes
//! piped scripts safe. There is no restart, no reverse execution,
//! and no source-line mapping: frames are the unit, exactly as in
//! `pmd decompile` / `pmd inspect` output. Breakpoints inside loops
//! hit on every iteration.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};

use crate::{run_with_debug_hook, DebugAction, DebugEvent, Program, DEBUG_QUIT};

const HELP: &str = "\
commands:\n\
  break <frame> | break fn <name> | break main   set breakpoint\n\
  breakpoints                                    list breakpoints\n\
  delete <frame|name> | clear                    remove breakpoint(s)\n\
  step (s)        one frame, into calls\n\
  next (n)        next frame at this call depth\n\
  finish          run until current function returns\n\
  continue (c)    run to next breakpoint\n\
  slots (vars)    computed slots of the current segment\n\
  print %<frame>  one slot value (p <frame>)\n\
  globals         module globals and values\n\
  where (bt)      call stack\n\
  frame           current frame details\n\
  trace on|off    print frames while running\n\
  quit (q)        abort\n\
(empty line repeats step/next/continue; EOF continues to the end)";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Run,
    Step,
    Next(u32),
    Finish(u32),
}

struct Debugger<R: BufRead, W: Write> {
    reader: R,
    writer: W,
    trace: bool,
    trace_frames: bool,
    started: bool,
    eof: bool,
    mode: Mode,
    frame_breakpoints: HashSet<usize>,
    fn_breakpoints: HashSet<String>,
    /// Function name -> entry frame (plus "main").
    entries: HashMap<String, usize>,
    /// Program output lines already flushed to the writer.
    flushed: usize,
    last_motion: Option<String>,
}

impl<R: BufRead, W: Write> Debugger<R, W> {
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.writer, "{line}");
        let _ = self.writer.flush();
    }

    fn flush_output(&mut self, event: &DebugEvent) {
        while self.flushed < event.output_lines.len() {
            let line = event.output_lines[self.flushed].clone();
            self.say(&line);
            self.flushed += 1;
        }
    }

    fn frame_line(event: &DebugEvent) -> String {
        let f = event.frame;
        format!(
            "frame {}: %{} = {} a={} b={} imm={} (in {}, depth {})",
            event.pc,
            event.pc,
            f.op.name(),
            f.a,
            f.b,
            f.imm,
            event.function,
            event.depth
        )
    }

    fn should_pause(&mut self, event: &DebugEvent) -> bool {
        if self.trace || self.eof {
            return false;
        }
        if !self.started {
            self.started = true;
            return true;
        }
        if self.frame_breakpoints.contains(&event.pc) {
            return true;
        }
        if self.fn_breakpoints.contains(event.function)
            && self.entries.get(event.function) == Some(&event.pc)
        {
            return true;
        }
        match self.mode {
            Mode::Run => false,
            Mode::Step => true,
            Mode::Next(depth) => event.depth <= depth,
            Mode::Finish(depth) => event.depth < depth,
        }
    }

    fn on_frame(&mut self, event: &DebugEvent) -> DebugAction {
        self.flush_output(event);
        if self.trace || self.trace_frames {
            self.say(&format!("trace {}", Self::frame_line(event)));
        }
        if !self.should_pause(event) {
            return DebugAction::Continue;
        }
        self.say(&format!("Stopped at {}", Self::frame_line(event)));
        loop {
            let _ = write!(self.writer, "(pmd) ");
            let _ = self.writer.flush();
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    // EOF: run to completion without more pauses.
                    self.eof = true;
                    self.mode = Mode::Run;
                    return DebugAction::Continue;
                }
                Ok(_) => {}
            }
            let mut cmd = line.trim().to_string();
            if cmd.is_empty() {
                match &self.last_motion {
                    Some(motion) => cmd = motion.clone(),
                    None => continue,
                }
            }
            let parts: Vec<&str> = cmd.split_whitespace().collect();
            match parts.as_slice() {
                ["help"] | ["h"] | ["?"] => self.say(HELP),
                ["quit"] | ["q"] => return DebugAction::Quit,
                ["step"] | ["s"] => {
                    self.mode = Mode::Step;
                    self.last_motion = Some("step".to_string());
                    return DebugAction::Continue;
                }
                ["next"] | ["n"] => {
                    self.mode = Mode::Next(event.depth);
                    self.last_motion = Some("next".to_string());
                    return DebugAction::Continue;
                }
                ["finish"] => {
                    self.mode = Mode::Finish(event.depth);
                    self.last_motion = Some("finish".to_string());
                    return DebugAction::Continue;
                }
                ["continue"] | ["c"] | ["run"] => {
                    self.mode = Mode::Run;
                    self.last_motion = Some("continue".to_string());
                    return DebugAction::Continue;
                }
                ["break", rest @ ..] | ["b", rest @ ..] => self.cmd_break(rest),
                ["breakpoints"] | ["list"] => {
                    let mut frames: Vec<usize> = self.frame_breakpoints.iter().copied().collect();
                    frames.sort_unstable();
                    let mut fns: Vec<&String> = self.fn_breakpoints.iter().collect();
                    fns.sort();
                    self.say(&format!(
                        "breakpoints: frames {frames:?}, functions {fns:?}"
                    ));
                }
                ["delete", target] => {
                    if let Ok(frame) = target.parse::<usize>() {
                        self.frame_breakpoints.remove(&frame);
                        self.say(&format!("deleted frame breakpoint {frame}"));
                    } else {
                        self.fn_breakpoints.remove(*target);
                        self.say(&format!("deleted function breakpoint {target}"));
                    }
                }
                ["clear"] => {
                    self.frame_breakpoints.clear();
                    self.fn_breakpoints.clear();
                    self.say("all breakpoints cleared");
                }
                ["slots"] | ["vars"] => {
                    let mut shown = 0;
                    for (i, slot) in event.slots.iter().enumerate() {
                        if let Some(value) = slot {
                            self.say(&format!(
                                "  %{} = {}",
                                event.segment_start + i,
                                value.describe()
                            ));
                            shown += 1;
                        }
                    }
                    if shown == 0 {
                        self.say("  (no computed slots yet)");
                    }
                }
                ["print", target] | ["p", target] => {
                    let idx = target.trim_start_matches('%').parse::<usize>();
                    match idx {
                        Ok(idx) if idx >= event.segment_start && idx < event.segment_end => {
                            match &event.slots[idx - event.segment_start] {
                                Some(value) => self.say(&format!("%{idx} = {}", value.describe())),
                                None => self.say(&format!("%{idx} is not computed yet")),
                            }
                        }
                        Ok(idx) => self.say(&format!(
                            "%{idx} is outside the current segment ({}..{})",
                            event.segment_start, event.segment_end
                        )),
                        Err(_) => self.say("usage: print %<frame>"),
                    }
                }
                ["globals"] => {
                    if event.prog.globals.is_empty() {
                        self.say("  (no globals)");
                    }
                    for (g, value) in event.prog.globals.iter().zip(event.globals.iter()) {
                        self.say(&format!(
                            "  {} {} = {}",
                            if g.is_const { "const" } else { "global" },
                            event.prog.global_name(g),
                            value.describe()
                        ));
                    }
                }
                ["where"] | ["bt"] => {
                    self.say(&format!(
                        "call stack: {} (depth {})",
                        event.call_stack.join(" > "),
                        event.depth
                    ));
                    if !event.args.is_empty() {
                        let args: Vec<String> = event.args.iter().map(|v| v.describe()).collect();
                        self.say(&format!("  args: {}", args.join(", ")));
                    }
                    if !event.captures.is_empty() {
                        let caps: Vec<String> =
                            event.captures.iter().map(|v| v.describe()).collect();
                        self.say(&format!("  captures: {}", caps.join(", ")));
                    }
                }
                ["frame"] | ["info"] => self.say(&Self::frame_line(event)),
                ["trace", "on"] => {
                    self.trace_frames = true;
                    self.say("frame tracing on");
                }
                ["trace", "off"] => {
                    self.trace_frames = false;
                    self.say("frame tracing off");
                }
                _ => self.say(&format!("unknown command {cmd:?} (try 'help')")),
            }
        }
    }

    fn cmd_break(&mut self, rest: &[&str]) {
        match rest {
            [target] => {
                if let Ok(frame) = target.parse::<usize>() {
                    self.frame_breakpoints.insert(frame);
                    self.say(&format!("breakpoint at frame {frame}"));
                } else if self.entries.contains_key(*target) {
                    self.fn_breakpoints.insert(target.to_string());
                    self.say(&format!(
                        "breakpoint at fn {target} (frame {})",
                        self.entries[*target]
                    ));
                } else {
                    self.say(&format!(
                        "no function {target:?} (functions: {})",
                        self.function_list()
                    ));
                }
            }
            ["fn", name] => {
                if self.entries.contains_key(*name) {
                    self.fn_breakpoints.insert(name.to_string());
                    self.say(&format!(
                        "breakpoint at fn {name} (frame {})",
                        self.entries[*name]
                    ));
                } else {
                    self.say(&format!(
                        "no function {name:?} (functions: {})",
                        self.function_list()
                    ));
                }
            }
            _ => self.say("usage: break <frame> | break fn <name> | break main"),
        }
    }

    fn function_list(&self) -> String {
        let mut names: Vec<(&String, &usize)> = self.entries.iter().collect();
        names.sort_by_key(|(_, entry)| **entry);
        names
            .iter()
            .map(|(name, entry)| format!("{name}@{entry}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Run `prog` under the debugger (`trace = false`, interactive
/// stdin commands) or the tracer (`trace = true`, print every
/// frame). Program output goes to `writer` as it is produced.
/// Returns `Err` only when the program itself fails.
pub fn run_debugger<R, W>(prog: &Program, trace: bool, reader: R, writer: W) -> Result<(), String>
where
    R: BufRead + Send + 'static,
    W: Write + Send + 'static,
{
    let mut entries: HashMap<String, usize> = prog
        .functions
        .iter()
        .map(|f| (prog.function_name(f).to_string(), f.entry as usize))
        .collect();
    entries.insert("main".to_string(), prog.main_entry);
    let debugger = std::sync::Arc::new(std::sync::Mutex::new(Debugger {
        reader,
        writer,
        trace,
        trace_frames: false,
        started: false,
        eof: false,
        mode: Mode::Run,
        frame_breakpoints: HashSet::new(),
        fn_breakpoints: HashSet::new(),
        entries,
        flushed: 0,
        last_motion: None,
    }));
    {
        let mut dbg = debugger.lock().unwrap();
        if trace {
            let list = dbg.function_list();
            dbg.say(&format!(
                "Pmd trace: {} frames, functions: {list}",
                prog.frames.len()
            ));
        } else {
            let list = dbg.function_list();
            dbg.say(&format!(
                "Pmd debugger: {} frames, functions: {list}. Type 'help'.",
                prog.frames.len()
            ));
        }
    }
    let hook_debugger = debugger.clone();
    let result = run_with_debug_hook(
        prog,
        Box::new(move |event| hook_debugger.lock().unwrap().on_frame(event)),
    );
    let mut dbg = debugger.lock().unwrap();
    match result {
        Ok(out) => {
            // Flush output printed by the final frame(s), which no
            // later frame event could flush.
            while dbg.flushed < out.lines.len() {
                let line = out.lines[dbg.flushed].clone();
                dbg.say(&line);
                dbg.flushed += 1;
            }
            dbg.say(if trace {
                "Trace finished."
            } else {
                "Program finished."
            });
            Ok(())
        }
        Err(e) if e == DEBUG_QUIT => {
            dbg.say("Debugger quit.");
            Ok(())
        }
        Err(e) => {
            dbg.say(&format!("Program error: {e}"));
            Err(e)
        }
    }
}
