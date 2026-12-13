import com.android.apksig.ApkSigner;
import java.io.File;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.security.KeyFactory;
import java.security.PrivateKey;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.security.spec.PKCS8EncodedKeySpec;
import java.util.Collections;

public class SignApk {
    public static void main(String[] args) throws Exception {
        PrivateKey key = KeyFactory.getInstance("RSA").generatePrivate(
            new PKCS8EncodedKeySpec(Files.readAllBytes(Paths.get(args[0]))));
        X509Certificate cert;
        try (java.io.InputStream in = Files.newInputStream(Paths.get(args[1]))) {
            cert = (X509Certificate) CertificateFactory.getInstance("X.509").generateCertificate(in);
        }
        ApkSigner.SignerConfig signer = new ApkSigner.SignerConfig.Builder(
            "rust-probe", key, Collections.singletonList(cert)).build();
        new ApkSigner.Builder(Collections.singletonList(signer))
            .setInputApk(new File(args[2])).setOutputApk(new File(args[3]))
            .setV1SigningEnabled(true).setV2SigningEnabled(true)
            .setV3SigningEnabled(false).setV4SigningEnabled(false).build().sign();
    }
}
