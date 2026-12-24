"""Check the merged Android manifest and the resources it references inside an APK or AAB."""
import argparse
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ANDROID = "{http://schemas.android.com/apk/res/android}"
ANDROID_URI = "http://schemas.android.com/apk/res/android"
DOMAINS = {
    "root", "file", "database", "sharedpref", "external",
    "device_root", "device_file", "device_database", "device_sharedpref",
}
RULES = {"fullBackupContent": "backup_rules", "dataExtractionRules": "data_extraction_rules"}
SECURITY_ATTR_IDS = {
    0x01010280: "allowBackup",
    0x010104EB: "fullBackupContent",
    0x0101063E: "dataExtractionRules",
    0x010104EC: "usesCleartextTraffic",
    0x0101000F: "debuggable",
    0x01010527: "networkSecurityConfig",
}
PROTO_XML_FILE_TYPE = 3


def check_manifest(manifest, references, version_code=None, release=False):
    if version_code is not None and manifest.get(ANDROID + "versionCode") != str(version_code):
        raise ValueError(
            f"manifest must declare android:versionCode={version_code} "
            f"(got {manifest.get(ANDROID + 'versionCode')!r})"
        )
    applications = manifest.findall("application")
    if len(applications) != 1:
        raise ValueError(f"manifest must declare exactly one <application> (got {len(applications)})")
    application = applications[0]
    if application.get(ANDROID + "allowBackup") != "false":
        raise ValueError("application must declare android:allowBackup=false")
    if release:
        cleartext = application.get(ANDROID + "usesCleartextTraffic")
        if cleartext != "false":
            raise ValueError(
                f"release application must declare android:usesCleartextTraffic=false (got {cleartext!r})"
            )
        debuggable = application.get(ANDROID + "debuggable")
        if debuggable not in (None, "false"):
            raise ValueError(
                f"release application must not be debuggable (got android:debuggable={debuggable!r})"
            )
        net_sec = application.get(ANDROID + "networkSecurityConfig")
        if net_sec is not None:
            raise ValueError(
                f"release application must not declare android:networkSecurityConfig (got {net_sec!r})"
            )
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


def _read_varint(buf, offset):
    value = 0
    shift = 0
    while offset < len(buf):
        byte = buf[offset]
        offset += 1
        if shift == 63 and byte > 0x01:
            raise ValueError("64-bit protobuf varint overflow")
        value |= (byte & 0x7F) << shift
        if not (byte & 0x80):
            return value, offset
        shift += 7
        if shift >= 70:
            raise ValueError("truncated or oversized protobuf varint")
    raise ValueError("unexpected EOF reading protobuf varint")


def _decode_pb(buf):
    offset = 0
    size = len(buf)
    fields = []
    while offset < size:
        tag, offset = _read_varint(buf, offset)
        field_no, wire = tag >> 3, tag & 7
        if wire == 0:
            val, offset = _read_varint(buf, offset)
        elif wire == 1:
            if offset + 8 > size:
                raise ValueError("truncated 64-bit protobuf field")
            val = int.from_bytes(buf[offset:offset + 8], "little")
            offset += 8
        elif wire == 2:
            length, offset = _read_varint(buf, offset)
            if offset + length > size:
                raise ValueError("truncated length-delimited protobuf field")
            val = buf[offset:offset + length]
            offset += length
        elif wire == 5:
            if offset + 4 > size:
                raise ValueError("truncated 32-bit protobuf field")
            val = int.from_bytes(buf[offset:offset + 4], "little")
            offset += 4
        else:
            raise ValueError(f"unsupported protobuf wire type {wire}")
        fields.append((field_no, wire, val))
    return fields


def _pb_text(raw):
    return raw.decode("utf-8")


def _pb_uint(raw):
    seen = False
    value = 0
    for fnum, wire, val in _decode_pb(raw):
        if fnum == 1 and wire == 0:
            if seen:
                raise ValueError("duplicate singular protobuf uint field")
            seen = True
            value = val
    return value


def _decode_compiled_item(item_bytes):
    """Decode an aapt.pb.Item (Reference or Primitive); reject duplicate/conflicting oneof fields."""
    decoded = None
    seen_oneof = False
    for fnum, wire, val in _decode_pb(item_bytes):
        if fnum in (1, 2, 3, 4, 5, 6, 7):
            if seen_oneof:
                raise ValueError("duplicate or conflicting aapt.pb.Item oneof field")
            seen_oneof = True
        if fnum == 1 and wire == 2:
            ref_type = 0
            seen_ref_type = False
            ref_id = None
            for rf, rw, rv in _decode_pb(val):
                if rf == 1 and rw == 0:
                    if seen_ref_type:
                        raise ValueError("duplicate Reference.type field")
                    seen_ref_type = True
                    ref_type = rv
                elif rf == 2 and rw == 0:
                    if ref_id is not None:
                        raise ValueError("duplicate Reference.id field")
                    ref_id = rv
            if ref_type != 0 or ref_id is None:
                return None
            decoded = f"@0x{ref_id:08x}"
        elif fnum == 7 and wire == 2:
            prim_val = None
            seen_prim = False
            for pf, pw, pv in _decode_pb(val):
                if seen_prim:
                    raise ValueError("duplicate or conflicting aapt.pb.Primitive oneof field")
                seen_prim = True
                if pf == 8 and pw == 0:
                    prim_val = "true" if pv else "false"
                elif pf == 6 and pw == 0:
                    masked = pv & 0xFFFFFFFF
                    if masked >= (1 << 31):
                        masked -= 1 << 32
                    prim_val = str(masked)
                elif pf == 7 and pw == 0:
                    prim_val = str(pv & 0xFFFFFFFF)
            decoded = prim_val
    return decoded


def _decode_proto_element(elem_bytes):
    name = None
    attrs = {}
    seen_res_ids = set()
    children = []
    for fnum, wire, val in _decode_pb(elem_bytes):
        if fnum == 3 and wire == 2:
            if name is not None:
                raise ValueError("duplicate XmlElement.name field")
            name = _pb_text(val)
        elif fnum == 4 and wire == 2:
            ns = ""
            seen_ns = False
            attr_name = None
            raw_value = ""
            seen_raw = False
            res_id = None
            has_compiled = False
            compiled = None
            for af, aw, av in _decode_pb(val):
                if af == 1 and aw == 2:
                    if seen_ns:
                        raise ValueError("duplicate XmlAttribute.namespace_uri field")
                    seen_ns = True
                    ns = _pb_text(av)
                elif af == 2 and aw == 2:
                    if attr_name is not None:
                        raise ValueError("duplicate XmlAttribute.name field")
                    attr_name = _pb_text(av)
                elif af == 3 and aw == 2:
                    if seen_raw:
                        raise ValueError("duplicate XmlAttribute.value field")
                    seen_raw = True
                    raw_value = _pb_text(av)
                elif af == 5 and aw == 0:
                    if res_id is not None:
                        raise ValueError("duplicate XmlAttribute.resource_id field")
                    res_id = av & 0xFFFFFFFF
                elif af == 6 and aw == 2:
                    if has_compiled:
                        raise ValueError("duplicate XmlAttribute.compiled_item field")
                    has_compiled = True
                    compiled = _decode_compiled_item(av)
            if res_id is not None and res_id != 0:
                if res_id in seen_res_ids:
                    raise ValueError(f"duplicate compiled XML attribute resource_id 0x{res_id:08x}")
                seen_res_ids.add(res_id)
                expected = SECURITY_ATTR_IDS.get(res_id)
                if expected is not None and (ns != ANDROID_URI or attr_name != expected):
                    raise ValueError(
                        f"security attribute resource_id 0x{res_id:08x} must use android:{expected} "
                        f"(got {{{ns}}}{attr_name})"
                    )
            if attr_name is not None:
                key = f"{{{ns}}}{attr_name}" if ns else attr_name
                if key in attrs:
                    raise ValueError(f"duplicate compiled XML attribute {key}")
                attrs[key] = (compiled if compiled is not None else "") if has_compiled else raw_value
        elif fnum == 5 and wire == 2:
            seen_node_oneof = False
            for cf, cw, cv in _decode_pb(val):
                if cf in (1, 2):
                    if seen_node_oneof:
                        raise ValueError("duplicate or conflicting XmlNode oneof field")
                    seen_node_oneof = True
                if cf == 1 and cw == 2:
                    children.append(_decode_proto_element(cv))
    if not name:
        raise ValueError("compiled proto XML element missing name")
    node = ET.Element(name, attrs)
    for child in children:
        node.append(child)
    return node


def from_proto_xml(raw_bytes):
    """Decode an AAPT2 proto-format XML document (aapt.pb.XmlNode) into an ElementTree."""
    root = None
    seen_node_oneof = False
    for fnum, wire, val in _decode_pb(raw_bytes):
        if fnum in (1, 2):
            if seen_node_oneof:
                raise ValueError("proto XML root has duplicate or conflicting XmlNode oneof field")
            seen_node_oneof = True
        if fnum == 1 and wire == 2:
            root = _decode_proto_element(val)
    if root is None:
        raise ValueError("proto XML document missing root element")
    return root


def _extract_aab_rule_resources(table_bytes):
    """Return {xml_name: (res_id_ref, archive_rel_path)} from base/resources.pb."""
    wanted = set(RULES.values())
    found = {}
    for pf, pw, pval in _decode_pb(table_bytes):
        if pf != 2 or pw != 2:
            continue
        pkg_id = 0
        seen_pkg_id = False
        types = []
        for fnum, wire, val in _decode_pb(pval):
            if fnum == 1 and wire == 2:
                if seen_pkg_id:
                    raise ValueError("AAB Package has duplicate package_id")
                seen_pkg_id = True
                pkg_id = _pb_uint(val)
            elif fnum == 3 and wire == 2:
                types.append(val)
        for tval in types:
            type_id = 0
            seen_type_id = False
            type_name = ""
            seen_type_name = False
            entries = []
            for fnum, wire, val in _decode_pb(tval):
                if fnum == 1 and wire == 2:
                    if seen_type_id:
                        raise ValueError("AAB Type has duplicate type_id")
                    seen_type_id = True
                    type_id = _pb_uint(val)
                elif fnum == 2 and wire == 2:
                    if seen_type_name:
                        raise ValueError("AAB Type has duplicate name")
                    seen_type_name = True
                    type_name = _pb_text(val)
                elif fnum == 3 and wire == 2:
                    entries.append(val)
            if type_name != "xml":
                continue
            for eval_bytes in entries:
                entry_id = 0
                seen_entry_id = False
                entry_name = ""
                seen_entry_name = False
                config_values = []
                for fnum, wire, val in _decode_pb(eval_bytes):
                    if fnum == 1 and wire == 2:
                        if seen_entry_id:
                            raise ValueError("AAB Entry has duplicate entry_id")
                        seen_entry_id = True
                        entry_id = _pb_uint(val)
                    elif fnum == 2 and wire == 2:
                        if seen_entry_name:
                            raise ValueError("AAB Entry has duplicate name")
                        seen_entry_name = True
                        entry_name = _pb_text(val)
                    elif fnum == 6 and wire == 2:
                        config_values.append(val)
                if entry_name not in wanted:
                    continue
                if entry_name in found:
                    raise ValueError(f"AAB defines duplicate xml/{entry_name} resource")
                if len(config_values) != 1:
                    raise ValueError(f"AAB must hold one unqualified xml/{entry_name}")
                cfg_bytes = b""
                value_bytes = None
                for cf, cw, cv in _decode_pb(config_values[0]):
                    if cf == 1 and cw == 2:
                        cfg_bytes += cv
                    elif cf == 2 and cw == 2:
                        if value_bytes is not None:
                            raise ValueError(f"AAB xml/{entry_name} has duplicate ConfigValue.value")
                        value_bytes = cv
                if cfg_bytes:
                    raise ValueError(f"AAB xml/{entry_name} must not have configuration qualifiers")
                file_path = None
                file_type = None
                if value_bytes is not None:
                    seen_val_oneof = False
                    for vf, vw, vv in _decode_pb(value_bytes):
                        if vf in (4, 5):
                            if seen_val_oneof:
                                raise ValueError(f"AAB xml/{entry_name} has conflicting Value oneof field")
                            seen_val_oneof = True
                        if vf == 4 and vw == 2:
                            seen_item_oneof = False
                            for itf, itw, itv in _decode_pb(vv):
                                if itf in (1, 2, 3, 4, 5, 6, 7):
                                    if seen_item_oneof:
                                        raise ValueError(f"AAB xml/{entry_name} has conflicting Item oneof field")
                                    seen_item_oneof = True
                                if itf == 5 and itw == 2:
                                    for frf, frw, frv in _decode_pb(itv):
                                        if frf == 1 and frw == 2:
                                            if file_path is not None:
                                                raise ValueError(f"AAB xml/{entry_name} has duplicate FileReference.path")
                                            file_path = _pb_text(frv)
                                        elif frf == 2 and frw == 0:
                                            if file_type is not None:
                                                raise ValueError(f"AAB xml/{entry_name} has duplicate FileReference.type")
                                            file_type = frv
                if not file_path or file_type != PROTO_XML_FILE_TYPE:
                    raise ValueError(f"AAB xml/{entry_name} must point to a compiled proto XML file")
                res_id = (pkg_id << 24) | (type_id << 16) | entry_id
                found[entry_name] = (f"@0x{res_id:08x}", file_path)
    missing = sorted(wanted - set(found))
    if missing:
        raise ValueError(f"AAB resources.pb missing xml resource(s): {', '.join(missing)}")
    return found


def from_aapt_tree(tree):
    """Read the element hierarchy and attributes from aapt2's compiled XML dump."""
    stack = []
    seen_res_ids = []
    root = None
    for line in tree.splitlines():
        width = len(line) - len(line.lstrip())
        line = line.strip()
        if line.startswith("E: "):
            while stack and width <= stack[-1][0]:
                stack.pop()
                seen_res_ids.pop()
            node = ET.Element(line.split()[1])
            if stack:
                stack[-1][1].append(node)
            else:
                root = node
            stack.append((width, node))
            seen_res_ids.append(set())
        elif line.startswith("A: "):
            key, value = line[3:].split("=", 1)
            res_match = re.search(r"\((0x[0-9a-fA-F]+)\)$", key)
            res_id = int(res_match.group(1), 16) if res_match else None
            key = re.sub(r"\(0x[0-9a-fA-F]+\)$", "", key)
            key = key.replace("http://schemas.android.com/apk/res/android:", ANDROID)
            if res_id is not None and res_id != 0:
                if res_id in seen_res_ids[-1]:
                    raise ValueError(f"duplicate compiled XML attribute resource_id 0x{res_id:08x}")
                seen_res_ids[-1].add(res_id)
                expected = SECURITY_ATTR_IDS.get(res_id)
                if expected is not None and key != ANDROID + expected:
                    raise ValueError(
                        f"security attribute resource_id 0x{res_id:08x} must use android:{expected} (got {key})"
                    )
            if key in node.attrib:
                raise ValueError(f"duplicate compiled XML attribute {key}")
            node.set(key, value.split('"')[1] if value.startswith('"') else value)
    if root is None:
        raise ValueError("aapt2 did not dump an XML document")
    return root


def check_apk(aapt2, apk, version_code=None, release=False):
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
    check_manifest(xml("AndroidManifest.xml"), references, version_code=version_code, release=release)
    check_rules(documents["fullBackupContent"], documents["dataExtractionRules"])


def check_aab(manifest_path, aab_path, version_code=None, release=False):
    merged_refs = {attr: "@xml/" + name for attr, name in RULES.items()}
    check_manifest(
        ET.parse(manifest_path).getroot(),
        merged_refs,
        version_code=version_code,
        release=release,
    )
    with zipfile.ZipFile(aab_path) as archive:
        try:
            table_bytes = archive.read("base/resources.pb")
            manifest_bytes = archive.read("base/manifest/AndroidManifest.xml")
        except KeyError as missing:
            raise ValueError(f"AAB is missing required base entry: {missing}") from missing
        resolved = _extract_aab_rule_resources(table_bytes)
        proto_refs = {}
        documents = {}
        for attr, name in RULES.items():
            ref_id, rel_path = resolved[name]
            proto_refs[attr] = ref_id
            entry_path = "base/" + rel_path.lstrip("/")
            try:
                rule_bytes = archive.read(entry_path)
            except KeyError as missing:
                raise ValueError(f"AAB is missing referenced XML resource {entry_path}") from missing
            documents[attr] = from_proto_xml(rule_bytes)
    check_manifest(
        from_proto_xml(manifest_bytes),
        proto_refs,
        version_code=version_code,
        release=release,
    )
    check_rules(documents["fullBackupContent"], documents["dataExtractionRules"])


def _enc_varint(value):
    out = bytearray()
    while True:
        part = value & 0x7F
        value >>= 7
        if value:
            out.append(part | 0x80)
        else:
            out.append(part)
            return bytes(out)


def _pb_msg(field_no, payload):
    return _enc_varint((field_no << 3) | 2) + _enc_varint(len(payload)) + payload


def _pb_varint_field(field_no, value):
    return _enc_varint((field_no << 3) | 0) + _enc_varint(value)


def _pb_str(field_no, text):
    return _pb_msg(field_no, text.encode("utf-8"))


def _enc_xml_attr(name, value, ns="", compiled=None, resource_id=None):
    parts = []
    if ns:
        parts.append(_pb_str(1, ns))
    parts.append(_pb_str(2, name))
    parts.append(_pb_str(3, value))
    if resource_id is not None:
        parts.append(_pb_varint_field(5, resource_id))
    if compiled is not None:
        parts.append(_pb_msg(6, compiled))
    return _pb_msg(4, b"".join(parts))


def _enc_xml_elem(name, attrs=(), children=()):
    parts = [_pb_str(3, name), *attrs]
    for child in children:
        parts.append(_pb_msg(5, _pb_msg(1, child)))
    return b"".join(parts)


def _enc_xml_doc(root_elem):
    return _pb_msg(1, root_elem)


def _enc_exclusions(domains):
    return [
        _enc_xml_elem("exclude", [_enc_xml_attr("domain", d), _enc_xml_attr("path", ".")])
        for d in sorted(domains)
    ]


def _enc_backup_rules(domains):
    return _enc_xml_doc(_enc_xml_elem("full-backup-content", children=_enc_exclusions(domains)))


def _enc_extraction_rules(domains):
    return _enc_xml_doc(_enc_xml_elem("data-extraction-rules", children=[
        _enc_xml_elem("cloud-backup", children=_enc_exclusions(domains)),
        _enc_xml_elem("device-transfer", children=_enc_exclusions(domains)),
        _enc_xml_elem(
            "cross-platform-transfer",
            [_enc_xml_attr("platform", "ios")],
            _enc_exclusions(domains),
        ),
    ]))


def _enc_proto_manifest(version_code, allow_backup, backup_ref, extraction_ref,
                        *, duplicate_allow_backup_prim=False, attr_ref_type=0,
                        uses_cleartext=None, debuggable=None):
    allow_prim = _pb_varint_field(8, 1 if allow_backup else 0)
    if duplicate_allow_backup_prim:
        allow_prim = _pb_varint_field(8, 0) + _pb_varint_field(8, 1)
    backup_ref_payload = _pb_varint_field(2, backup_ref)
    if attr_ref_type:
        backup_ref_payload = _pb_varint_field(1, attr_ref_type) + backup_ref_payload
    app_attrs = [
        _enc_xml_attr(
            "allowBackup",
            "true" if allow_backup else "false",
            ns=ANDROID_URI,
            compiled=_pb_msg(7, allow_prim),
        ),
        _enc_xml_attr(
            "fullBackupContent",
            "@xml/backup_rules",
            ns=ANDROID_URI,
            compiled=_pb_msg(1, backup_ref_payload),
        ),
        _enc_xml_attr(
            "dataExtractionRules",
            "@xml/data_extraction_rules",
            ns=ANDROID_URI,
            compiled=_pb_msg(1, _pb_varint_field(2, extraction_ref)),
        ),
    ]
    if uses_cleartext is not None:
        app_attrs.append(
            _enc_xml_attr(
                "usesCleartextTraffic",
                "true" if uses_cleartext else "false",
                ns=ANDROID_URI,
                compiled=_pb_msg(7, _pb_varint_field(8, 1 if uses_cleartext else 0)),
            )
        )
    if debuggable is not None:
        app_attrs.append(
            _enc_xml_attr(
                "debuggable",
                "true" if debuggable else "false",
                ns=ANDROID_URI,
                compiled=_pb_msg(7, _pb_varint_field(8, 1 if debuggable else 0)),
            )
        )
    app = _enc_xml_elem("application", app_attrs)
    root = _enc_xml_elem("manifest", [
        _enc_xml_attr(
            "versionCode",
            str(version_code),
            ns=ANDROID_URI,
            compiled=_pb_msg(7, _pb_varint_field(6, version_code)),
        ),
    ], [app])
    return _enc_xml_doc(root)


def _enc_resources_pb(extra_qualified_backup=False, *, conflict_item_ref=False, conflict_compound=False):
    def config_val(path, cfg=b"", add_item_ref=False, add_compound=False):
        file_ref = _pb_str(1, path) + _pb_varint_field(2, PROTO_XML_FILE_TYPE)
        item = _pb_msg(5, file_ref)
        if add_item_ref:
            item += _pb_msg(1, _pb_varint_field(2, 0x7F010099))
        val = _pb_msg(4, item)
        if add_compound:
            val += _pb_msg(5, b"")
        return _pb_msg(6, (_pb_msg(1, cfg) if cfg else b"") + _pb_msg(2, val))

    backup_entry = (
        _pb_msg(1, b"")
        + _pb_str(2, "backup_rules")
        + config_val(
            "res/xml/backup_rules.xml",
            add_item_ref=conflict_item_ref,
            add_compound=conflict_compound,
        )
    )
    if extra_qualified_backup:
        backup_entry += config_val("res/xml-v31/backup_rules.xml", cfg=_pb_varint_field(17, 31))
    extraction_entry = (
        _pb_msg(1, _pb_varint_field(1, 1))
        + _pb_str(2, "data_extraction_rules")
        + config_val("res/xml/data_extraction_rules.xml")
    )
    xml_type = (
        _pb_msg(1, _pb_varint_field(1, 1))
        + _pb_str(2, "xml")
        + _pb_msg(3, backup_entry)
        + _pb_msg(3, extraction_entry)
    )
    pkg = _pb_msg(1, _pb_varint_field(1, 0x7F)) + _pb_str(2, "ink.kalem") + _pb_msg(3, xml_type)
    return _pb_msg(2, pkg)


def _write_test_aab(path, *, version_code=100301, allow_backup=False, backup_domains=DOMAINS,
                    extraction_domains=DOMAINS, extra_qualified_backup=False,
                    duplicate_allow_backup_prim=False, attr_ref_type=0,
                    conflict_xml_node_text=False, conflict_item_ref=False, conflict_compound=False,
                    uses_cleartext=None, debuggable=None):
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr(
            "base/resources.pb",
            _enc_resources_pb(
                extra_qualified_backup,
                conflict_item_ref=conflict_item_ref,
                conflict_compound=conflict_compound,
            ),
        )
        archive.writestr(
            "base/manifest/AndroidManifest.xml",
            _enc_proto_manifest(
                version_code,
                allow_backup,
                0x7F010000,
                0x7F010001,
                duplicate_allow_backup_prim=duplicate_allow_backup_prim,
                attr_ref_type=attr_ref_type,
                uses_cleartext=uses_cleartext,
                debuggable=debuggable,
            ),
        )
        rules_bytes = _enc_backup_rules(backup_domains)
        if conflict_xml_node_text:
            rules_bytes += _pb_str(2, "conflict")
        archive.writestr("base/res/xml/backup_rules.xml", rules_bytes)
        archive.writestr(
            "base/res/xml/data_extraction_rules.xml",
            _enc_extraction_rules(extraction_domains),
        )


def self_test():
    references = {attr: "@xml/" + name for attr, name in RULES.items()}
    good = ET.Element("manifest", {ANDROID + "versionCode": "100301"})
    application = ET.SubElement(good, "application", {ANDROID + attr: ref for attr, ref in references.items()})
    application.set(ANDROID + "allowBackup", "false")
    check_manifest(good, references, version_code=100301)

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        merged_manifest = tmp_dir / "AndroidManifest.xml"
        ET.ElementTree(good).write(merged_manifest, encoding="utf-8", xml_declaration=True)

        valid_aab = tmp_dir / "valid.aab"
        _write_test_aab(valid_aab)
        check_aab(merged_manifest, valid_aab, version_code=100301)

        bad_rules_aab = tmp_dir / "bad-rules.aab"
        _write_test_aab(bad_rules_aab, backup_domains=DOMAINS - {"database"})
        try:
            check_aab(merged_manifest, bad_rules_aab, version_code=100301)
        except ValueError as error:
            if "exclude every backup domain" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted weakened packaged backup_rules.xml")

        bad_backup_aab = tmp_dir / "bad-backup.aab"
        _write_test_aab(bad_backup_aab, allow_backup=True)
        try:
            check_aab(merged_manifest, bad_backup_aab, version_code=100301)
        except ValueError as error:
            if "allowBackup" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted packaged allowBackup=true")

        bad_override_aab = tmp_dir / "bad-override.aab"
        _write_test_aab(bad_override_aab, extra_qualified_backup=True)
        try:
            check_aab(merged_manifest, bad_override_aab, version_code=100301)
        except ValueError as error:
            if "one unqualified" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted qualified backup resource override")

        bad_vcode_aab = tmp_dir / "bad-vcode.aab"
        _write_test_aab(bad_vcode_aab, version_code=999999)
        try:
            check_aab(merged_manifest, bad_vcode_aab, version_code=100301)
        except ValueError as error:
            if "versionCode" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted mismatched packaged versionCode")

        dup_prim_aab = tmp_dir / "dup-prim.aab"
        _write_test_aab(dup_prim_aab, duplicate_allow_backup_prim=True)
        try:
            check_aab(merged_manifest, dup_prim_aab, version_code=100301)
        except ValueError as error:
            if "duplicate or conflicting" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted duplicate conflicting allowBackup Primitive values")

        attr_ref_aab = tmp_dir / "attr-ref.aab"
        _write_test_aab(attr_ref_aab, attr_ref_type=1)
        try:
            check_aab(merged_manifest, attr_ref_aab, version_code=100301)
        except ValueError as error:
            if "fullBackupContent" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted attribute reference (?0x...) for fullBackupContent")

        node_text_aab = tmp_dir / "node-text.aab"
        _write_test_aab(node_text_aab, conflict_xml_node_text=True)
        try:
            check_aab(merged_manifest, node_text_aab, version_code=100301)
        except ValueError as error:
            if "XmlNode oneof" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted conflicting XmlNode element+text")

        item_ref_aab = tmp_dir / "item-ref.aab"
        _write_test_aab(item_ref_aab, conflict_item_ref=True)
        try:
            check_aab(merged_manifest, item_ref_aab, version_code=100301)
        except ValueError as error:
            if "Item oneof" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted conflicting Item file+ref")

        compound_aab = tmp_dir / "compound.aab"
        _write_test_aab(compound_aab, conflict_compound=True)
        try:
            check_aab(merged_manifest, compound_aab, version_code=100301)
        except ValueError as error:
            if "Value oneof" not in str(error):
                raise
        else:
            raise ValueError("AAB guard accepted conflicting Value item+compound_value")

        release_good = ET.Element("manifest", {ANDROID + "versionCode": "100301"})
        release_app = ET.SubElement(release_good, "application", {ANDROID + attr: ref for attr, ref in references.items()})
        release_app.set(ANDROID + "allowBackup", "false")
        release_app.set(ANDROID + "usesCleartextTraffic", "false")
        check_manifest(release_good, references, version_code=100301, release=True)
        release_app.set(ANDROID + "debuggable", "false")
        check_manifest(release_good, references, version_code=100301, release=True)
        release_manifest = tmp_dir / "AndroidManifest-release.xml"
        ET.ElementTree(release_good).write(release_manifest, encoding="utf-8", xml_declaration=True)

        valid_release_aab = tmp_dir / "valid-release.aab"
        _write_test_aab(valid_release_aab, uses_cleartext=False, debuggable=None)
        check_aab(release_manifest, valid_release_aab, version_code=100301, release=True)

        cleartext_aab = tmp_dir / "cleartext-release.aab"
        _write_test_aab(cleartext_aab, uses_cleartext=True, debuggable=False)
        try:
            check_aab(release_manifest, cleartext_aab, version_code=100301, release=True)
        except ValueError as error:
            if "usesCleartextTraffic" not in str(error):
                raise
        else:
            raise ValueError("release AAB guard accepted usesCleartextTraffic=true")

        missing_cleartext_aab = tmp_dir / "missing-cleartext-release.aab"
        _write_test_aab(missing_cleartext_aab, uses_cleartext=None, debuggable=False)
        try:
            check_aab(release_manifest, missing_cleartext_aab, version_code=100301, release=True)
        except ValueError as error:
            if "usesCleartextTraffic" not in str(error):
                raise
        else:
            raise ValueError("release AAB guard accepted missing usesCleartextTraffic")

        debuggable_aab = tmp_dir / "debuggable-release.aab"
        _write_test_aab(debuggable_aab, uses_cleartext=False, debuggable=True)
        try:
            check_aab(release_manifest, debuggable_aab, version_code=100301, release=True)
        except ValueError as error:
            if "debuggable" not in str(error):
                raise
        else:
            raise ValueError("release AAB guard accepted debuggable=true")
        check_aab(merged_manifest, debuggable_aab, version_code=100301, release=False)

        aapt_release_ok = (
            "E: manifest (line=1)\n"
            "  E: application (line=2)\n"
            "    A: http://schemas.android.com/apk/res/android:allowBackup(0x01010280)=false\n"
            "    A: http://schemas.android.com/apk/res/android:usesCleartextTraffic(0x010104ec)=false\n"
            "    A: http://schemas.android.com/apk/res/android:fullBackupContent(0x010104eb)=@0x7f010000\n"
            "    A: http://schemas.android.com/apk/res/android:dataExtractionRules(0x0101063e)=@0x7f010001\n"
        )
        aapt_refs = {"fullBackupContent": "@0x7f010000", "dataExtractionRules": "@0x7f010001"}
        check_manifest(from_aapt_tree(aapt_release_ok), aapt_refs, release=True)
        aapt_debuggable = aapt_release_ok + "    A: http://schemas.android.com/apk/res/android:debuggable(0x0101000f)=true\n"
        try:
            check_manifest(from_aapt_tree(aapt_debuggable), aapt_refs, release=True)
        except ValueError as error:
            if "debuggable" not in str(error):
                raise
        else:
            raise ValueError("release APK guard accepted debuggable=true")

        aapt_dup_debuggable = (
            aapt_release_ok
            + "    A: http://schemas.android.com/apk/res/android:debuggable(0x0101000f)=true\n"
            + "    A: http://schemas.android.com/apk/res/android:debuggable(0x0101000f)=false\n"
        )
        try:
            from_aapt_tree(aapt_dup_debuggable)
        except ValueError as error:
            if "duplicate" not in str(error):
                raise
        else:
            raise ValueError("aapt parser accepted duplicate debuggable attributes")

        aapt_spoof_id = aapt_release_ok + "    A: spoofed(0x0101000f)=true\n"
        try:
            from_aapt_tree(aapt_spoof_id)
        except ValueError as error:
            if "0x0101000f" not in str(error):
                raise
        else:
            raise ValueError("aapt parser accepted spoofed debuggable resource_id")

        aapt_netsec = aapt_release_ok + "    A: http://schemas.android.com/apk/res/android:networkSecurityConfig(0x01010527)=@0x7f010099\n"
        try:
            check_manifest(from_aapt_tree(aapt_netsec), aapt_refs, release=True)
        except ValueError as error:
            if "networkSecurityConfig" not in str(error):
                raise
        else:
            raise ValueError("release APK guard accepted networkSecurityConfig")

        spoof_proto_doc = _enc_xml_doc(
            _enc_xml_elem(
                "manifest",
                [],
                [
                    _enc_xml_elem(
                        "application",
                        [
                            _enc_xml_attr(
                                "spoofed",
                                "true",
                                ns=ANDROID_URI,
                                resource_id=0x0101000F,
                                compiled=_pb_msg(7, _pb_varint_field(8, 1)),
                            )
                        ],
                    )
                ],
            )
        )
        try:
            from_proto_xml(spoof_proto_doc)
        except ValueError as error:
            if "0x0101000f" not in str(error):
                raise
        else:
            raise ValueError("proto XML decoder accepted spoofed debuggable resource_id")

    try:
        _read_varint(b"\x80" * 9 + b"\x02", 0)
    except ValueError as error:
        if "overflow" not in str(error):
            raise
    else:
        raise ValueError("protobuf varint decoder accepted 2^64 overflow")

    try:
        check_manifest(good, references, version_code=999999)
    except ValueError as error:
        if "versionCode" not in str(error):
            raise
    else:
        raise ValueError("backup guard accepted mismatched versionCode")
    application.set(ANDROID + "allowBackup", "true")
    try:
        check_manifest(good, references)
    except ValueError as error:
        if "allowBackup" in str(error):
            print("Planted allowBackup=true, mismatched versionCode, and tampered AABs rejected")
            return
        raise
    raise ValueError("backup guard accepted planted allowBackup=true")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--aab", action="store_true")
    parser.add_argument("--apk-only", action="store_true")
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--version-code", type=int, default=None)
    parser.add_argument("files", nargs="*", metavar="FILE")
    args = parser.parse_args()
    if args.self_test and not args.files:
        self_test()
    elif args.aab and len(args.files) == 2 and not args.self_test and not args.apk_only:
        manifest, aab = args.files
        check_aab(manifest, aab, version_code=args.version_code, release=args.release)
        print(f"Backups disabled and versionCode verified in merged manifest and packaged {aab}")
    elif args.apk_only and len(args.files) == 2 and not args.self_test and not args.aab:
        apk, aapt2 = args.files
        check_apk(aapt2, apk, version_code=args.version_code, release=args.release)
        print(f"Backups and manifest policy verified in {apk}")
    elif len(args.files) == 3 and not args.self_test and not args.aab and not args.apk_only:
        manifest, apk, aapt2 = args.files
        check_manifest(
            ET.parse(manifest).getroot(),
            {attr: "@xml/" + name for attr, name in RULES.items()},
            version_code=args.version_code,
            release=args.release,
        )
        check_apk(aapt2, apk, version_code=args.version_code, release=args.release)
        print(f"Backups disabled in merged manifest and {apk}")
    else:
        parser.error("expected --self-test, [--release] [--version-code N] MERGED_MANIFEST APK AAPT2, --apk-only [--release] APK AAPT2, or --aab [--release] [--version-code N] MERGED_MANIFEST AAB")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, ET.ParseError, subprocess.CalledProcessError, zipfile.BadZipFile) as exc:
        raise SystemExit(f"Android backup check: {exc}") from exc
