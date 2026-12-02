/// Script that gives an HTML document in a sandboxed frame working `localStorage`,
/// `sessionStorage` and `document.cookie`. Without `allow-same-origin` the browser throws on all
/// of them, and reports that use them at start (MultiQC) hang. The shim keeps the values in
/// memory for as long as the page lives, which is all a viewer needs. It is added to what the
/// viewer receives only; a download stays byte for byte.
pub struct StorageShim;

impl StorageShim {
    /// The `<script>` element.
    const SCRIPT: &'static str = concat!(
        "<script>(function(){",
        "function Memory(){var d={};return {",
        "getItem:function(k){return Object.prototype.hasOwnProperty.call(d,k)?d[k]:null;},",
        "setItem:function(k,v){d[k]=String(v);},",
        "removeItem:function(k){delete d[k];},",
        "clear:function(){d={};},",
        "key:function(i){var n=Object.keys(d);return i<n.length?n[i]:null;},",
        "get length(){return Object.keys(d).length;}};}",
        "['localStorage','sessionStorage'].forEach(function(n){",
        "try{window[n].getItem('x');return;}catch(e){}",
        "try{Object.defineProperty(window,n,{value:Memory(),configurable:true});}catch(e){}});",
        "try{var c=document.cookie;}catch(e){var jar={};",
        "try{Object.defineProperty(document,'cookie',{configurable:true,",
        "get:function(){return Object.keys(jar).map(function(k){return k+'='+jar[k];}).join('; ');},",
        "set:function(s){var p=String(s).split(';')[0],i=p.indexOf('=');",
        "if(i>0){jar[p.slice(0,i).trim()]=p.slice(i+1);}}});}catch(e){}}",
        "})();</script>"
    );

    /// The beginning of a document with the shim inserted where it runs before the document's own
    /// scripts but after a `<!DOCTYPE>` (which must stay first, or the browser switches to quirks
    /// mode): behind the `<head>` tag, else behind `<html>`, else behind the doctype, else in
    /// front.
    ///
    /// # Arguments
    /// * `head` - The first bytes of the document, enough to contain the opening tags
    pub fn inject(head: &[u8]) -> Vec<u8> {
        let at = Self::insertion_point(head);
        let mut result = Vec::with_capacity(head.len() + Self::SCRIPT.len());
        result.extend_from_slice(&head[..at]);
        result.extend_from_slice(Self::SCRIPT.as_bytes());
        result.extend_from_slice(&head[at..]);
        result
    }

    /// Offset in `head` the shim is inserted at, see [`Self::inject`].
    ///
    /// # Arguments
    /// * `head` - The first bytes of the document
    fn insertion_point(head: &[u8]) -> usize {
        for tag in [&b"<head"[..], b"<html"] {
            if let Some(end) = Self::end_of_tag(head, tag) {
                return end;
            }
        }
        if head.starts_with(b"<!")
            && let Some(end) = head.iter().position(|byte| *byte == b'>')
        {
            return end + 1;
        }
        0
    }

    /// Offset behind the `>` of the first tag that starts with `tag` (case-insensitive, and not a
    /// longer name such as `<header`), `None` if there is none.
    ///
    /// # Arguments
    /// * `head` - The bytes to search
    /// * `tag` - Start of the tag including `<`, lower case
    fn end_of_tag(head: &[u8], tag: &[u8]) -> Option<usize> {
        let lower: Vec<u8> = head.iter().map(u8::to_ascii_lowercase).collect();
        let mut from = 0;
        while let Some(found) = lower[from..]
            .windows(tag.len())
            .position(|window| window == tag)
            .map(|position| position + from)
        {
            let after = found + tag.len();
            if matches!(
                lower.get(after),
                Some(b'>' | b' ' | b'/' | b'\t' | b'\n' | b'\r')
            ) {
                return lower[after..]
                    .iter()
                    .position(|byte| *byte == b'>')
                    .map(|position| after + position + 1);
            }
            from = after;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The part of `result` before and after the shim.
    ///
    /// # Arguments
    /// * `result` - Output of `inject`
    fn around_shim(result: &[u8]) -> (String, String) {
        let text = String::from_utf8(result.to_vec()).unwrap();
        let start = text.find("<script>(function(){").unwrap();
        let end = start + StorageShim::SCRIPT.len();
        (text[..start].to_string(), text[end..].to_string())
    }

    /// The shim goes behind the `<head>` tag, after the doctype.
    #[test]
    fn goes_behind_head() {
        let (before, after) = around_shim(&StorageShim::inject(
            b"<!DOCTYPE html>\n<html lang=\"en\"><HEAD data-x=\"1\"><title>t</title>",
        ));
        assert_eq!(
            before,
            "<!DOCTYPE html>\n<html lang=\"en\"><HEAD data-x=\"1\">"
        );
        assert_eq!(after, "<title>t</title>");
    }

    /// `<header>` is not `<head>`: the shim waits for the real head or `<html>`.
    #[test]
    fn header_is_not_head() {
        let (before, _) = around_shim(&StorageShim::inject(b"<html><header></header><head>"));
        assert_eq!(before, "<html><header></header><head>");
        let (before, after) = around_shim(&StorageShim::inject(b"<html><header>x</header>"));
        assert_eq!(before, "<html>");
        assert_eq!(after, "<header>x</header>");
    }

    /// Without head and html tags it goes behind the doctype, and in front of a bare fragment.
    #[test]
    fn falls_back_to_doctype_then_start() {
        let (before, after) = around_shim(&StorageShim::inject(b"<!doctype html><p>x</p>"));
        assert_eq!(
            (before.as_str(), after.as_str()),
            ("<!doctype html>", "<p>x</p>")
        );
        let (before, after) = around_shim(&StorageShim::inject(b"<p>x</p>"));
        assert_eq!((before.as_str(), after.as_str()), ("", "<p>x</p>"));
    }
}
