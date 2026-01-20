use quick_xml::{
    Writer,
    events::{BytesDecl, Event},
};
use std::env::args;
use std::fs::{File, read_to_string};
use std::io::{BufWriter, Cursor, Write};
use std::process::exit;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
struct WinccAlarm {
    id: u32,
    _name: String,
    message: String,
    field_info: String,
    class: String,
    trigger_tag: String,
    trigger_bit: u8,
    _ack_tag: String,
    _ack_bit: Option<u8>,
    _plc_ack_tag: String,
    _plc_ack_bit: Option<u8>,
    _group: String,
    _report: bool,
    _info_text: String,
}

impl WinccAlarm {
    /// Parses TIA Portal export after saving in Excel as tab delimited txt
    /// Requires replacing extra newlines and quotes used by Excel formatting
    fn from_tab_delim(text: &str) -> WinccAlarm {
        let mut split = text.split('\t');

        let id = split.next().unwrap().parse::<u32>().unwrap();
        let name = split.next().unwrap().to_string();
        let message = split.next().unwrap().to_string();
        let field_info = split.next().unwrap().to_string();
        let class = split.next().unwrap().to_string();
        let trigger_tag = tag_substitutions(split.next().unwrap(), get_substitutions());
        let trigger_bit = split.next().unwrap().parse::<u8>().unwrap();
        let ack_tag = split.next().unwrap().to_string();
        let ack_bit = split.next().unwrap().parse::<u8>().ok();
        let plc_ack_tag = split.next().unwrap().to_string();
        let plc_ack_bit = split.next().unwrap().parse::<u8>().ok();
        let group = split.next().unwrap().to_string();
        let report = split.next().unwrap().to_lowercase() == "true";
        let info_text = split.next().unwrap().to_string();

        WinccAlarm {
            id,
            _name: name,
            message,
            field_info,
            class,
            trigger_tag,
            trigger_bit,
            _ack_tag: ack_tag,
            _ack_bit: ack_bit,
            _plc_ack_tag: plc_ack_tag,
            _plc_ack_bit: plc_ack_bit,
            _group: group,
            _report: report,
            _info_text: info_text,
        }
    }
}

fn get_substitutions() -> &'static [(&'static str, &'static str)] {
    static SUBS_STRING: OnceLock<String> = OnceLock::new();
    static SUBSTITUTIONS: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    SUBSTITUTIONS.get_or_init(|| {
        SUBS_STRING
            .get_or_init(|| read_to_string("substitutions.txt").unwrap())
            .lines()
            .map(|l| {
                let (left, right) = l.split_once(';').unwrap();
                (left.trim(), right.trim())
            })
            .collect()
    })
}

fn tag_substitutions(tag_name: &str, replacements: &[(&str, &str)]) -> String {
    let mut buf = tag_name.to_string();
    for &replacement in replacements {
        buf = buf.replace(replacement.0, replacement.1);
    }
    buf
}

/// Inserts tag references in FTView ME alarm messages
/// Quick and dirty for Satos TSQ program, needs rewrite if needed for general usage
fn insert_ref_tags(msg: &str, ref_str: &str) -> String {
    if ref_str.is_empty() {
        return msg.to_string();
    }

    let start = ref_str.find('<').unwrap() + 1;
    let end = ref_str.find('>').unwrap();
    let ref_props = ref_str[start..end]
        .split(';')
        .map(|prop| {
            if prop.is_empty() {
                return ("", "");
            }
            let (prop_name, prop_val) = prop.trim().split_once('=').unwrap();
            (prop_name.trim(), prop_val.trim())
        })
        .collect::<Vec<_>>();

    let ref_tag = tag_substitutions(
        ref_props.iter().find(|&p| p.0 == "Tag").unwrap().1,
        get_substitutions(),
    );

    let ref_len = tag_substitutions(
        ref_props.iter().find(|&p| p.0 == "Length").unwrap().1,
        get_substitutions(),
    );

    msg.replace(
        "<field ref=\"0\" />",
        &format!("/*N:{ref_len} {{[SATOS]{ref_tag}}} NOFILL DP:1*/"),
    )
}

fn print_help() {
    println!(
        "Usage: converter <WinCC Alarms Path> <FTVME XML Path> \n\
        \n\
        Export alarms from WinCC in TIA Portal, then open the exported file in Excel\n\
        and save as a tab delimited txt file to be used by this program\n\
        \n\
        Use 'substitutions.txt' to determine text substitutions from WinCC HMI tags\n\
        to AB PLC tags using a single semicolon delimited pair on each line\n"
    );
}

fn main() {
    let arg1 = args().nth(1);
    if let Some(a) = arg1 {
        if a.to_lowercase() == "help" || a.to_ascii_lowercase() == "h" || a == "-h" || a == "--help"
        {
            print_help();
            exit(0);
        }
    }

    let wincc_path = args().nth(1).unwrap_or_else(|| {
        println!("\x1b[31;1mError: Missing path to WinCC alarm exports\x1b[0m\n");
        print_help();
        exit(1);
    });

    let ftv_path = args().nth(2).unwrap_or_else(|| {
        println!("\x1b[31;1mError: Missing path to save FTView XML file\x1b[0m\n");
        print_help();
        exit(1);
    });

    let file_content = std::fs::read_to_string(wincc_path)
        .unwrap()
        .replace("\t\"", "\t")
        .replace("\"\"", "\"")
        .replace("\"\t", "\t")
        .replace("\n\t", "\t");

    let alarms = file_content
        .lines()
        .skip(1)
        .map(WinccAlarm::from_tab_delim)
        .collect::<Vec<_>>();

    let mut writer = Writer::new_with_indent(Cursor::new(Vec::<u8>::new()), b' ', 4);
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .unwrap();
    let root = writer.create_element("alarms").with_attributes([
        ("version", "1.0"),
        ("product", "{E44CB020-C21D-11D3-8A3F-0010A4EF3494}"),
        ("id", "Alarms"),
    ]);
    root.write_inner_content(|writer| {
        writer
            .create_element("alarm")
            .with_attributes([
                ("history-size", "128"),
                ("capacity-high-warning", "90"),
                ("capacity-high-high-warning", "99"),
                ("display-name", ""),
                ("hold-time", "250"),
                ("max-update-rate", "1.00"),
                ("embedded-server-update-rate", "1.00"),
                ("silence-tag", ""),
                ("remote-silence-exp", ""),
                ("remote-ack-all-exp", ""),
                ("status-reset-tag", ""),
                ("remote-status-reset-exp", ""),
                ("close-display-tag", ""),
                ("remote-close-display-exp", ""),
                ("use-alarm-identifier", "false"),
                ("capacity-high-warning-tag", ""),
                ("capacity-high-high-warning-tag", ""),
                ("capacity-overrun-tag", ""),
                ("remote-clear-history-exp", ""),
            ])
            .write_inner_content(|writer| {
                writer
                    .create_element("triggers")
                    .write_inner_content(|writer| {
                        for alarm in &alarms {
                            writer
                                .create_element("trigger")
                                .with_attributes([
                                    ("id", format!("T{}", alarm.id).as_str()),
                                    ("type", "value"),
                                    ("ack-all-value", "0"),
                                    ("use-ack-all", "false"),
                                    ("ack-tag", ""),
                                    (
                                        "exp",
                                        format!(
                                            "{{[SATOS]{}.{}}}",
                                            alarm.trigger_tag, alarm.trigger_bit
                                        )
                                        .as_str(),
                                    ),
                                    ("message-tag", ""),
                                    ("message-handshake-exp", ""),
                                    ("message-notification-tag", ""),
                                    ("remote-ack-exp", ""),
                                    ("remote-ack-handshake-tags", ""),
                                    ("label", alarm.class.as_str()),
                                    ("handshake-tag", ""),
                                ])
                                .write_empty()?;
                        }
                        Ok(())
                    })?;

                writer
                    .create_element("messages")
                    .write_inner_content(|writer| {
                        for alarm in &alarms {
                            writer
                                .create_element("message")
                                .with_attributes([
                                    ("id", format!("M{}", alarm.id).as_str()),
                                    ("trigger-value", "1"),
                                    ("identifier", "1"),
                                    ("trigger", format!("#T{}", alarm.id).as_str()),
                                    ("backcolor", "#FF0000"),
                                    ("forecolor", "#FFFFFF"),
                                    ("audio", "false"),
                                    ("display", "true"),
                                    ("print", "true"),
                                    ("message-to-tag", "false"),
                                    ("text", &insert_ref_tags(&alarm.message, &alarm.field_info)),
                                ])
                                .write_empty()?;
                        }
                        Ok(())
                    })?;
                Ok(())
            })?;
        Ok(())
    })
    .unwrap();

    BufWriter::new(
        File::options()
            .write(true)
            .open(&ftv_path)
            .unwrap_or_else(|_| File::create_new(ftv_path).unwrap()),
    )
    .write_all(&writer.into_inner().into_inner())
    .unwrap();
}
