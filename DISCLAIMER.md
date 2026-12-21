# Legal Disclaimer & Liability Notice

**Effective Date:** April 2026

---

## ⚠️ IMPORTANT NOTICE

**ZYNKBOT IS PROVIDED "AS IS" WITHOUT WARRANTY OF ANY KIND.**

This software is an **experimental, privacy-first AI assistant** for personal and educational use. It is **NOT certified, audited, or guaranteed** for any specific regulatory compliance, including but not limited to HIPAA, GDPR, or COPPA.

---

## No Warranties

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF:
- ✗ MERCHANTABILITY
- ✗ FITNESS FOR A PARTICULAR PURPOSE
- ✗ NON-INFRINGEMENT
- ✗ REGULATORY COMPLIANCE
- ✗ DATA SECURITY OR PRIVACY
- ✗ ACCURACY OR RELIABILITY

---

## Limitation of Liability

IN NO EVENT SHALL THE AUTHORS, CONTRIBUTORS, OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES, OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT, OR OTHERWISE, ARISING FROM, OUT OF, OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE, INCLUDING BUT NOT LIMITED TO:

- Data breaches, loss, or corruption
- Privacy violations or regulatory penalties
- AI-generated misinformation or harmful content
- System failures or security vulnerabilities
- Direct, indirect, incidental, special, consequential, or punitive damages
- Loss of profits, revenue, data, or business opportunities

---

## HIPAA Mode Disclaimer

### ⚠️ HIPAA MODE IS NOT HIPAA-COMPLIANT

Zynkbot's HIPAA mode is a production feature designed as a serious architectural foundation for privacy-compliant healthcare use. It includes:
- PHI detection (Protected Health Information): a message with a structured identifier in it is not sent, and identifiers in recalled text are removed before the model call
- No stored conversation: no new memories and no conversation history in HIPAA mode
- Audit logging infrastructure
- Content filtering

This is a commercial feature available for licensing. It represents a genuine architectural commitment to HIPAA-aligned privacy — not a demo or proof-of-concept.

**HOWEVER:**

1. **This is NOT a certified HIPAA-compliant system**
2. **No guarantees of legal compliance are provided**
3. **You are solely responsible for HIPAA compliance in your deployment**
4. **We do not provide Business Associate Agreements (BAAs)**

### If You Use HIPAA Mode in Healthcare:

**YOU MUST:**
- Engage a qualified HIPAA compliance consultant
- Conduct comprehensive security risk assessments
- Implement any additional encryption, authentication, and access controls required by your deployment
- Execute your own Business Associate Agreements
- Maintain audit documentation
- Train your workforce on HIPAA regulations

**YOU ACKNOWLEDGE:**
- You have assessed the risks and determined this software meets your requirements
- You will not hold the developers liable for any compliance failures
- This is a framework you must secure and certify yourself

---

## Containment Modes Disclaimer

Zynkbot includes "containment modes" (witness/sovereign/guardian/child/hipaa) for content filtering.

**THESE ARE NOT FOOLPROOF SAFETY SYSTEMS.**

- AI safety filters can be bypassed or fail
- No content filtering system is 100% reliable
- You are responsible for monitoring usage, especially by minors
- The developers are not liable for harmful content that bypasses filters

**Parental supervision is required when used by children.**

---

## AI-Generated Content Disclaimer

Zynkbot uses large language models (LLMs) to generate responses.

**AI-GENERATED CONTENT MAY BE:**
- Inaccurate, misleading, or factually incorrect
- Biased, offensive, or inappropriate
- Copyrighted material reproduced without authorization
- Hallucinated information presented as fact

**DO NOT:**
- Use AI responses for medical, legal, or financial advice
- Rely on AI-generated information without verification
- Assume AI responses are factually accurate or safe
- Use this system for critical decision-making

**YOU ARE RESPONSIBLE FOR:**
- Verifying the accuracy of AI-generated information
- Evaluating the appropriateness of AI responses
- Supervising usage by minors or vulnerable individuals
- Any consequences of acting on AI-generated advice

---

## Data Privacy & Security

### Local Processing
Zynkbot is designed for **local, offline AI processing** with no data sent to external servers (unless you configure API-based models).

**HOWEVER:**
- No guarantees of data security are provided
- Local data can still be vulnerable to malware, theft, or unauthorized access
- You are responsible for securing your own system
- Database encryption is your responsibility
- Network security is your responsibility

### No Liability for Data Breaches
The developers **SHALL NOT BE LIABLE** for:
- Data breaches or unauthorized access
- Loss or corruption of personal data
- Privacy violations or identity theft
- Misuse of data by third parties

---

## Regulatory Compliance

### No Compliance Guarantees
Zynkbot is **NOT certified or audited** for compliance with:
- HIPAA (Health Insurance Portability and Accountability Act)
- GDPR (General Data Protection Regulation)
- COPPA (Children's Online Privacy Protection Act)
- CCPA (California Consumer Privacy Act)
- Any other data protection or privacy regulation

### Your Responsibility
If you deploy Zynkbot in a regulated environment, **YOU ARE SOLELY RESPONSIBLE FOR:**
- Achieving and maintaining compliance
- Conducting risk assessments and audits
- Implementing required safeguards
- Obtaining necessary certifications
- Training personnel on regulations
- Maintaining compliance documentation

---

## Licensing for Commercial Use

### Personal and Noncommercial Use
Zynkbot is available for personal, internal business, nonprofit, educational, research, humanitarian and other noncommercial use under the Zynkbot Community Source License (see [LICENSE](LICENSE)).

### Commercial Licensing
For commercial use, enterprise deployment, or healthcare applications:
- **Contact the developers** for licensing terms
- **No warranties or guarantees** are provided even with commercial licenses
- **You remain responsible** for compliance and security
- **No BAAs or indemnification** are included

---

## Third-Party Components

Zynkbot uses third-party libraries and models, including:
- SQLite (database)
- Candle ML framework (Rust-based machine learning)
- BERT models (embeddings, NER, safety classification)
- Local LLM models (.gguf format - optional)
- Tauri framework (desktop application)
- React (user interface)

**Each component has its own license and disclaimer.**
The developers of Zynkbot are not responsible for issues arising from third-party components.

---

## Use at Your Own Risk

BY DOWNLOADING, INSTALLING, OR USING ZYNKBOT, YOU ACKNOWLEDGE AND AGREE THAT:

1. You have read and understood this disclaimer
2. You accept all risks associated with using this software
3. You will not hold the developers liable for any damages or losses
4. You are responsible for compliance with applicable laws and regulations
5. You will use this software responsibly and ethically
6. You understand this is experimental software without guarantees

---

## Indemnification

You agree to **indemnify, defend, and hold harmless** the developers, contributors, and copyright holders from any claims, damages, losses, liabilities, costs, and expenses (including attorney's fees) arising from:
- Your use or misuse of Zynkbot
- Your violation of any laws or regulations
- Your breach of this disclaimer
- Any harm caused by your deployment of this software
- Any claims by third parties arising from your use

---

## Modifications & Updates

This disclaimer may be updated at any time without notice. Your continued use of Zynkbot constitutes acceptance of any modifications.

**Check this file regularly for updates.**

---

## Governing Law

This disclaimer shall be governed by and construed in accordance with the laws of the State of Vermont, United States, without regard to its conflict of law provisions.

---

## Contact

**For questions about this disclaimer:**
- Email: matt@containai.ai
- GitHub Issues: https://github.com/MSkill1/zynkbot/issues

**We do not provide:**
- Legal advice
- Compliance consulting
- Warranties or guarantees
- Indemnification or liability coverage

---

## Acknowledgment

**BY USING ZYNKBOT, YOU ACKNOWLEDGE THAT YOU HAVE READ, UNDERSTOOD, AND AGREE TO BE BOUND BY THIS DISCLAIMER.**

**IF YOU DO NOT AGREE, DO NOT USE THIS SOFTWARE.**

---

**Last Updated:** April 2026
**Version:** 2.0
