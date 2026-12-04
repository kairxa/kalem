"""Check the merged Android manifest and the resources it references inside an APK."""
import argparse
import re
import subprocess
import xml.etree.ElementTree as ET

ANDROID = "{http://schemas.android.com/apk/res/android}"
DOMAINS = {
    "root", "file", "database", "sharedpref", "external",
    "device_root", "device_file", "device_database", "device_sharedpref",
}
RULES = {"fullBackupContent": "backup_rules", "dataExtractionRules": "data_extraction_rules"}


def check_manifest(manifest, references):
    application = manifest.find("application")
    if application is None or application.get(ANDROID + "allowBackup") != "false":
        raise ValueError("application must declare android:allowBackup=false")
    for attr, reference in references.items():
        if application.get(ANDROID + attr) != reference:
            raise ValueError(f"application must use {reference} for {attr}")


def check_exclusions(section):
    if any(child.tag != "exclude" or child.get("path") != "." for child in section):
        raise ValueError(f"{section.tag} must contain only whole-domain exclusions")
    domains = [child.get("domain") for child in section]
    if len(domains) != len(DOMAINS) or set(domains) != DOMAINS:
        raise ValueError(f"{section.tag} must exclude every backup domain")


def check_rules(legacy, modern):
    if legacy.tag != "full-backup-content" or modern.tag != "data-extraction-rules":
        raise ValueError("unexpected backup rule document")
    check_exclusions(legacy)
    sections = {child.tag: child for child in modern}
    if len(modern) != 3 or set(sections) != {
        "cloud-backup", "device-transfer", "cross-platform-transfer",
    }:
        raise ValueError("missing or duplicate backup/transfer section")
    if sections["cross-platform-transfer"].get("platform") != "ios":
        raise ValueError("cross-platform-transfer must cover iOS")
    for section in sections.values():
        check_exclusions(section)


def from_aapt_tree(tree):
    """Read the element hierarchy and attributes from aapt2's compiled XML dump."""
    stack = []
    root = None
    for line in tree.splitlines():
        width = len(line) - len(line.lstrip())
        line = line.strip()
        if line.startswith("E: "):
            while stack and width <= stack[-1][0]:
                stack.pop()
            node = ET.Element(line.split()[1])
            if stack:
                stack[-1][1].append(node)
            else:
                root = node
            stack.append((width, node))
        elif line.startswith("A: "):
            key, value = line[3:].split("=", 1)
            key = re.sub(r"\(0x[0-9a-f]+\)$", "", key)
            key = key.replace("http://schemas.android.com/apk/res/android:", ANDROID)
            node.set(key, value.split('"')[1] if value.startswith('"') else value)
    if root is None:
        raise ValueError("aapt2 did not dump an XML document")
    return root


def check_apk(aapt2, apk):
    def dump(*args):
        return subprocess.check_output([aapt2, "dump", args[0], apk, *args[1:]], text=True)

    def xml(path):
        return from_aapt_tree(dump("xmltree", "--file", path))

    resources = dump("resources")
    references = {}
    documents = {}
    for attr, name in RULES.items():
        entry = re.search(rf"^ +resource (0x[0-9a-f]+) xml/{name}$\n((?:^      .*\n)+)",
                          resources, re.MULTILINE)
        files = re.findall(r"^ +\(\) \(file\) (\S+) type=XML$", entry[2], re.MULTILINE) if entry else []
        if len(files) != 1 or len(entry[2].splitlines()) != 1:
            raise ValueError(f"APK must hold one unqualified xml/{name}")
        references[attr] = "@" + entry[1]
        documents[attr] = xml(files[0])
    check_manifest(xml("AndroidManifest.xml"), references)
    check_rules(documents["fullBackupContent"], documents["dataExtractionRules"])


def self_test():
    references = {attr: "@xml/" + name for attr, name in RULES.items()}
    good = ET.Element("manifest")
    application = ET.SubElement(good, "application", {ANDROID + attr: ref for attr, ref in references.items()})
    application.set(ANDROID + "allowBackup", "false")
    check_manifest(good, references)
    application.set(ANDROID + "allowBackup", "true")
    try:
        check_manifest(good, references)
    except ValueError as error:
        if "allowBackup" in str(error):
            print("Planted allowBackup=true rejected")
            return
        raise
    raise ValueError("backup guard accepted planted allowBackup=true")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("files", nargs="*", metavar="FILE")
    args = parser.parse_args()
    if args.self_test and not args.files:
        self_test()
    elif len(args.files) == 3 and not args.self_test:
        manifest, apk, aapt2 = args.files
        check_manifest(ET.parse(manifest).getroot(), {attr: "@xml/" + name for attr, name in RULES.items()})
        check_apk(aapt2, apk)
        print(f"Backups disabled in merged manifest and {apk}")
    else:
        parser.error("expected --self-test or MERGED_MANIFEST APK AAPT2")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, ET.ParseError, subprocess.CalledProcessError) as exc:
        raise SystemExit(f"Android backup check: {exc}") from exc
