//! Keeps other programs' code out of the engine, because it sees every key the user presses.

use windows_sys::Win32::System::Threading::*;

/// Each Windows protection and its flags. None of them can be turned off again.
pub const PROTECTIONS: [(PROCESS_MITIGATION_POLICY, u32); 4] = [
    // No old-style plug-ins, such as AppInit libraries and other programs' window hooks.
    (ProcessExtensionPointDisablePolicy, 1),
    // No libraries from network drives or downloaded by a sandboxed program, and System32 first.
    (ProcessImageLoadPolicy, 0b111),
    // No code made while running.
    (ProcessDynamicCodePolicy, 1),
    // Only libraries signed by Microsoft.
    (ProcessSignaturePolicy, 1),
];

/// Turns the protections on. An older Windows may lack one, and the engine still works without it.
pub fn keep_foreign_code_out() {
    for (policy, flags) in PROTECTIONS {
        unsafe { SetProcessMitigationPolicy(policy, (&raw const flags).cast(), size_of::<u32>()) };
    }
}
