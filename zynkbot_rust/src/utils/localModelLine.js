// The line under a model file on the Current Model page.
//
// Until 2026-12-09 it read "On this device, offline, slower". Matt, that evening: it says
// offline "but it doesn't actually mention the word privacy ... It should be clear that
// this is your private, totally private, personal on your phone model".
//
// What the line may claim: the model runs on the device, and with it chosen no message is
// sent to a company that runs AI models. It does not say "nothing leaves the device": a web
// search, when one is asked for, still sends its search words to the search engine.

/** `sizeText` is the file's size as shown ("2.5 GB"), or empty when it is not known. */
export function localModelLine(sizeText) {
  return 'Private: runs on this device, and your messages go to no AI company. Works offline, slower'
    + (sizeText ? ' · ' + sizeText : '');
}
