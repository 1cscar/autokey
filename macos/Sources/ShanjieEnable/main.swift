import Foundation
import MachO
import Security
import ShanjieInstall

/// autokey has no Developer ID, so no signature satisfies this: every build takes the ad-hoc path (docs/spec/install-and-update.md §6.3).
/// The team ID goes here if the project gets one.
private let developerIDRequirement =
    #"anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = "AUTOKEY-HAS-NO-TEAM""#

#if SHANJIE_RELEASE_BUILD
private let isReleaseBuild = true
#else
private let isReleaseBuild = false
#endif

private func selfIsDeveloperID() -> Bool? {
    var code: SecCode?
    guard SecCodeCopySelf([], &code) == errSecSuccess, let code else { return nil }
    let validity = SecCodeCheckValidity(code, [], nil)
    guard validity == errSecSuccess else { return nil }
    func check(_ text: String) -> OSStatus? {
        var requirement: SecRequirement?
        guard SecRequirementCreateWithString(text as CFString, [], &requirement) == errSecSuccess,
              let requirement else { return nil }
        return SecCodeCheckValidity(code, [], requirement)
    }
    guard let team = check(developerIDRequirement) else { return nil }
    let identifier = team == errSecSuccess ? check(#"identifier "io.github.1cscar.inputmethod.autokey.enable""#) : nil
    return EnableCommand.isDeveloperID(validity: validity, team: team, identifier: identifier, releaseBuild: isReleaseBuild)
}

private func hostSatisfiesRequirement(_ bundle: URL) -> Bool {
    let text = developerIDRequirement + #" and identifier "io.github.1cscar.inputmethod.autokey""#
    var code: SecStaticCode?
    var requirement: SecRequirement?
    guard SecStaticCodeCreateWithPath(bundle as CFURL, [], &code) == errSecSuccess, let code,
          SecRequirementCreateWithString(text as CFString, [], &requirement) == errSecSuccess,
          let requirement else { return false }
    let flags = SecCSFlags(rawValue: kSecCSStrictValidate | kSecCSCheckAllArchitectures | kSecCSCheckNestedCode)
    return SecStaticCodeCheckValidity(code, flags, requirement) == errSecSuccess
}

private func hasGraphicAccess() -> Bool {
    var attributes = SessionAttributeBits()
    return SessionGetInfo(callerSecuritySession, nil, &attributes) == errSecSuccess && attributes.contains(.sessionHasGraphicAccess)
}

func executablePath() -> String? {
    var size: UInt32 = 0
    _ = _NSGetExecutablePath(nil, &size)
    var buffer = [CChar](repeating: 0, count: Int(size))
    guard _NSGetExecutablePath(&buffer, &size) == 0 else { return nil }
    return buffer.withUnsafeBufferPointer { pointer in
        pointer.baseAddress.flatMap { String(validatingCString: $0) }
    }
}

func emit(_ message: String) {
    FileHandle.standardError.write(Data("\(message)\n".utf8))
}

func finish(_ report: EnableCommand.Report) -> Never {
    report.messages.forEach(emit)
    exit(report.exitCode)
}

if let paths = EnableCommand.swapPaths(Array(CommandLine.arguments.dropFirst())) {
    exit(EnableCommand.swap(staged: paths.staged, installed: paths.installed) ? 0 : 1)
}
guard EnableCommand.acceptsArguments(Array(CommandLine.arguments.dropFirst())) else {
    finish(EnableCommand.report(.usage))
}
let home = getpwuid(getuid()).map { String(cString: $0.pointee.pw_dir) } ?? ""
guard !home.isEmpty, let executable = executablePath(), let signed = selfIsDeveloperID(),
      let host = EnableCommand.host(executablePath: executable, home: home, selfIsDeveloperID: signed,
                                    hostSatisfiesRequirement: hostSatisfiesRequirement) else {
    finish(EnableCommand.report(.invalidHost))
}
func hostStillTrusted() -> Bool {
    guard signed else { return true }
    return EnableCommand.host(executablePath: executable, home: home, selfIsDeveloperID: signed,
                              hostSatisfiesRequirement: hostSatisfiesRequirement)?.bundleURL == host.bundleURL
}
finish(EnableCommand.run(host: host, macOSMajorVersion: ProcessInfo.processInfo.operatingSystemVersion.majorVersion,
                         hasGraphicAccess: hasGraphicAccess(), hostStillTrusted: hostStillTrusted, emit: emit))
